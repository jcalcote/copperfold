use super::*;
pub(super) const UNITS: [(&str, f64); 4] =
    [("mil", 25.4), ("in", 25400.), ("µm", 1.), ("mm", 1000.)];
#[derive(Default, Clone, PartialEq)]
pub(super) struct Draft {
    pub rows: Vec<StackLayer>,
    pub details: StackDetails,
    pub invalid: HashMap<(usize, bool), String>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Role {
    Mask(usize),

    Foil(usize),
    Gap(usize),
}
impl Default for Role {
    fn default() -> Self {
        Self::Foil(0)
    }
}
impl Role {
    fn index(self) -> usize {
        match self {
            Self::Gap(i) | Self::Foil(i) => i,
            _ => 0,
        }
    }
    fn example(self) -> &'static str {
        match self {
            Self::Mask(_) => "SM-001",
            Self::Gap(_) => "Core-043",
            _ => "CF-004",
        }
    }
}
impl Draft {
    /// A construction preset may reset physical values but never removes
    /// electrical definitions or rebinds a partial drill to a different stack.
    fn preset_rows(&self, count: u8) -> Option<Vec<StackLayer>> {
        let mut next = preset(count);
        for (i, r) in self.rows.iter().enumerate() {
            if r.plane.is_none() && r.via_types.is_empty() {
                continue;
            }
            let j = next.iter().position(|q| q.layer == r.layer)?;
            for ty in &r.via_types {
                let end = next.iter().position(|q| q.layer == ty.end)?;
                if end <= j
                    || ty.micro && end != j + 1
                    || ty
                        .lands_um
                        .iter()
                        .any(|(l, _)| !next[j..=end].iter().any(|q| q.layer == *l))
                {
                    return None;
                }
                if !(r.layer == Layer::TopCopper && ty.end == Layer::BottomCopper) {
                    let old_end = self.rows.iter().position(|q| q.layer == ty.end)?;
                    if old_end <= i
                        || self.rows[i..=old_end]
                            .iter()
                            .map(|q| q.layer)
                            .ne(next[j..=end].iter().map(|q| q.layer))
                    {
                        return None;
                    }
                }
            }
            next[j].plane = r.plane;
            next[j].via_types.clone_from(&r.via_types);
        }
        Some(next)
    }

    fn material(&self, r: Role) -> String {
        match r {
            Role::Mask(i) => self.details.masks[i].material.clone(),
            Role::Gap(i) => self.rows[i].material.clone(),
            _ => self
                .details
                .foils
                .get(&self.rows[r.index()].layer.key())
                .cloned()
                .unwrap_or_default(),
        }
    }
    fn assign(&mut self, r: Role, value: String) {
        match r {
            Role::Mask(i) => self.details.masks[i].material = value,
            Role::Gap(i) => self.rows[i].material = value,
            _ => {
                let key = self.rows[r.index()].layer.key();
                if value.is_empty() {
                    self.details.foils.remove(&key);
                } else {
                    self.details.foils.insert(key, value);
                }
            }
        }
    }
    fn mirror(&mut self, r: Role) {
        let last = self.rows.len() - 1;
        let other = match r {
            Role::Mask(i) => {
                self.details.masks[1 - i] = self.details.masks[i].clone();
                return;
            }
            Role::Gap(i) => {
                let j = last - 1 - i;
                self.rows[j].dielectric_um = self.rows[i].dielectric_um;
                self.rows[j].dk_milli = self.rows[i].dk_milli;
                Role::Gap(j)
            }
            _ => {
                let i = r.index();
                let j = last - i;
                self.rows[j].copper_um = self.rows[i].copper_um;
                Role::Foil(j)
            }
        };
        self.assign(other, self.material(r));
    }
    fn pair(&mut self, r: Role) {
        if self.details.symmetry {
            self.mirror(r)
        }
    }
    fn reflect(&mut self, down: bool) {
        let n = self.rows.len();
        self.mirror(Role::Mask(usize::from(!down)));
        for i in 0..n / 2 {
            self.mirror(Role::Foil(if down { i } else { n - 1 - i }));
            self.mirror(Role::Gap(if down { i } else { n - 2 - i }));
        }
        self.details.symmetry = true;
    }
}
struct Pending {
    owner: Option<Id>,
    revision: Option<ProjectRevision>,
    snapshot: Draft,
    dialog: Dialog,
}
pub(super) enum Dialog {
    Material(Role, String),
    Mirror,
    Reload,
}
#[derive(Default)]
pub(in crate::desktop::ui) struct Editor {
    pub(in crate::desktop::ui) hidden: u64,
    pub(in crate::desktop::ui) error: String,
    pub(super) draft: Draft,
    pub(super) base: Draft,
    pub(super) undo: Vec<Draft>,
    pub(super) redo: Vec<Draft>,
    pub(super) protected: DrawingFoils,
    pub(super) revision: Option<ProjectRevision>,
    pub(super) owner: Option<Id>,
    pub(super) implicit: bool,
    pub(super) effective: f64,
    pub(super) reviewed: bool,
    pub(super) tab: usize,
    pub(super) unit: usize,
    pub(super) width: String,
    pub(super) length: String,
    dialog: Option<Pending>,
    selected: Role,
    pub(super) nets: Vec<(Id, String)>,
    pub(super) first_column: usize,
    pub(super) section_capacity: usize,
    pub(super) last_section_selection: Option<(usize, usize)>,
    pub(super) via: Option<(usize, usize)>,
}
fn native_scale(unit: usize, dk: bool) -> f64 {
    if dk { 1000. } else { UNITS[unit].1 }
}
impl Editor {
    pub(in crate::desktop::ui) fn deciding(&self) -> bool {
        self.dialog.is_some()
    }
    pub(super) fn ask(&mut self, dialog: Dialog) {
        self.dialog = Some(Pending {
            owner: self.owner,
            revision: self.revision,
            snapshot: self.draft.clone(),
            dialog,
        });
    }
    fn take_decision(&mut self) -> Option<Pending> {
        let p = self.dialog.take()?;
        if self.owner == p.owner
            && self.revision == p.revision
            && self.draft == p.snapshot
            && match &p.dialog {
                Dialog::Material(role, _) => match role {
                    Role::Mask(i) => *i < 2,
                    Role::Foil(i) => *i < self.draft.rows.len(),
                    Role::Gap(i) => *i < self.draft.rows.len().saturating_sub(1),
                },
                _ => true,
            }
        {
            Some(p)
        } else {
            self.error = "Stack changed. Reopen the dialog for the current layer.".into();
            None
        }
    }

    pub(super) fn clear_selection(&mut self) {
        self.selected = Role::Foil(0);
        self.via = None;
        self.dialog = None;
    }
    #[cfg(test)]
    pub(in crate::desktop::ui) fn begin_picker(&mut self) {
        self.ask(Dialog::Material(Role::Foil(0), String::new()));
    }
    #[cfg(test)]
    pub(in crate::desktop::ui) fn change_thickness(&mut self) {
        self.draft.rows[0].copper_um =
            eda_model::Microns::from_nm(self.draft.rows[0].copper_um.nm() + 10_000).unwrap();
        self.reviewed = true;
    }
    #[cfg(test)]
    pub(in crate::desktop::ui) fn four(&mut self) {
        self.draft.rows = preset(4);
        self.reviewed = true;
    }
    pub(in crate::desktop::ui) fn editing(&self) -> bool {
        self.draft != self.base
    }
    pub(in crate::desktop::ui) fn reset(&mut self) {
        *self = Self {
            hidden: self.hidden,
            unit: self.unit,
            ..Default::default()
        }
    }
    pub(super) fn reset_history(&mut self) {
        self.base = self.draft.clone();
        self.undo.clear();
        self.redo.clear();
        self.revision = None;
        self.error.clear();
        self.reviewed = false;
        self.dialog = None;
    }
    pub(super) fn record(&mut self, before: Draft) {
        if before != self.draft {
            self.undo.push(before);
            self.redo.clear();
            self.error.clear();
            self.reviewed = false;
        }
    }
    pub(super) fn history(&mut self, redo: bool) {
        if self.deciding() {
            return;
        }
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(d) = from.pop() {
            to.push(std::mem::replace(&mut self.draft, d));
            self.reviewed = false;
            self.error.clear();
            self.clear_selection();
        }
    }
    pub(in crate::desktop::ui) fn history_button(
        &mut self,
        ui: &mut egui::Ui,
        redo: bool,
        quick: bool,
    ) {
        let enabled = !(if redo { &self.redo } else { &self.undo }).is_empty();
        let title = if redo { "Redo Stackup" } else { "Undo Stackup" };
        let clicked = if quick {
            crate::desktop::surface::quick(ui, if redo { "Redo" } else { "Undo" }, title, enabled)
        } else {
            ui.add_enabled(enabled, egui::Button::new(title)).clicked()
        };
        if clicked {
            self.history(redo)
        }
    }
    pub(super) fn total(&self) -> f64 {
        self.draft
            .rows
            .iter()
            .map(|r| (r.copper_um.um() + r.dielectric_um.um()) / 1000.)
            .sum()
    }
    pub(super) fn review_z(&self) -> bool {
        if !self.implicit || (self.total() - self.effective).abs() < 1e-8 {
            return false;
        }
        let mut rows = self.draft.rows.clone();
        rows[0].material.clone_from(&self.base.rows[0].material);
        rows != self.base.rows
    }
    pub(super) fn summary(&self) -> String {
        let mm = if self.implicit && !self.review_z() {
            self.effective
        } else {
            self.total()
        };
        format!("{} copper · {:.6} mm", self.draft.rows.len(), mm)
    }
    pub(super) fn cycle(&mut self) {
        if self.draft.invalid.is_empty() {
            self.unit = (self.unit + 1) % 4
        } else {
            self.error = "Correct invalid values before switching units".into()
        }
    }
    pub(in crate::desktop::ui) fn tools(
        &mut self,
        ui: &mut egui::Ui,
        state: Option<&ProjectState>,
    ) {
        self.presets(ui);
        if let Some(s) = state
            && ui.button("Create Via Types from Used Vias").clicked()
        {
            let before = self.draft.clone();
            let mut board = s.pcb.board.clone();
            board.stack = self.draft.rows.clone();
            let mut added = 0;
            for v in &s.pcb.vias {
                if v.layer_mask == 3 || board.via_type(v.layer_mask).is_some() {
                    continue;
                }
                if !board.retains_drill(&s.pcb.board, v) {
                    self.error = "Restore the used spans before creating types.".into();
                    ui.close();
                    return;
                }
                if let Some([a, end]) = board.terminals(v.layer_mask)
                    && let Some(row) = board.stack.iter_mut().find(|r| r.layer == a)
                {
                    row.via_types.push(ViaType {
                        end,
                        micro: s.pcb.board.laser(v),
                        lands_um: vec![],
                    });
                    added += 1;
                }
            }
            self.draft.rows = board.stack;
            self.tab = 1;
            self.record(before);
            if added == 0 {
                self.error = "All used spans already have definitions.".into()
            }
            ui.close();
        }
        if ui.button("Measurement Units    Ctrl+Q").clicked() {
            self.cycle();
            ui.close()
        }
    }
    pub(super) fn presets(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(
            self.protected.replaceable() && self.draft.invalid.is_empty(),
            |ui| {
                ui.menu_button("Presets", |ui| {
                    for n in [2, 4, 6, 8, 10, 12, 16] {
                        let rows = self.draft.preset_rows(n);
                        let reason = "Review planes, via definitions, land overrides and partial spans before replacing these layers.";
                        if ui.add_enabled(rows.is_some(), egui::Button::new(format!("{n} Layers")))
                            .on_disabled_hover_text(reason)
                            .clicked() && let Some(rows) = rows
                        {
                            let before = self.draft.clone();
                            self.draft.rows = rows;
                            self.draft
                                .details
                                .foils
                                .retain(|k, _| self.draft.rows.iter().any(|r| r.layer.key() == *k));
                            if self.draft.details.symmetry {
                                self.draft.reflect(true);
                            }
                            self.clear_selection();
                            self.record(before);
                            ui.close()
                        }
                    }
                })
            },
        )
        .response
        .on_disabled_hover_text(BOUND);
    }
    pub(in crate::desktop::ui) fn controls(&mut self, ui: &mut egui::Ui, menu: bool) {
        if menu {
            self.history_button(ui, false, false);
            self.history_button(ui, true, false);
        }
        if self.draft.rows.is_empty() {
            return;
        }
        let i = self.selected.index();
        let last = self.draft.rows.len() - 1;
        let sym = self.draft.details.symmetry;
        let inner = i > 0 && i < last;
        let removable =
            inner
                && [i, if sym { last - i } else { i }].into_iter().all(|k| {
                    let r = &self.draft.rows[k];
                    self.protected.free(r.layer)
                        && r.via_types.is_empty()
                        && r.plane.is_none()
                        && !self.draft.rows.iter().flat_map(|v| &v.via_types).any(|v| {
                            v.end == r.layer || v.lands_um.iter().any(|(l, _)| *l == r.layer)
                        })
                });
        for (op, enabled) in [
            ("Insert Layer Above", i > 0),
            ("Insert Layer Below", i < last),
        ] {
            ui.add_enabled_ui(
                enabled
                    && last + 1 + if sym { 2 } else { 1 } <= 64
                    && self.draft.invalid.is_empty(),
                |ui| {
                    ui.menu_button(op, |ui| {
                        let mut insert = ui.button("Signal").clicked().then_some(None);
                        ui.menu_button("Plane", |ui| {
                            for (id, name) in &self.nets {
                                if ui.button(name).clicked() {
                                    insert = Some(Some(*id));
                                }
                            }
                        });
                        if let Some(net) = insert {
                            let before = self.draft.clone();
                            self.alter(op, i);
                            if self.draft.rows.len() > last + 1 {
                                let k = self.selected.index();
                                self.draft.rows[k].plane = net;
                                self.record(before);
                            }
                            ui.close();
                        }
                    });
                },
            );
        }
        for (op, enabled, reason) in [
            (
                "Layer Up",
                inner && i > 1 && !sym,
                "Only inner foils · release symmetry before moving",
            ),
            (
                "Layer Down",
                inner && i + 1 < last && !sym,
                "Only inner foils · release symmetry before moving",
            ),
            ("Delete Layer", removable, BOUND),
        ] {
            if ui
                .add_enabled(
                    enabled && self.draft.invalid.is_empty(),
                    egui::Button::new(op),
                )
                .on_disabled_hover_text(reason)
                .clicked()
            {
                let before = self.draft.clone();
                self.alter(op, i);
                self.record(before);
                if menu {
                    ui.close()
                }
                break;
            }
        }
    }
    fn alter(&mut self, op: &str, i: usize) {
        self.via = None;
        let rows = &mut self.draft.rows;
        let last = rows.len() - 1;
        let sym = self.draft.details.symmetry;
        match op {
            "Add Layer" | "Insert Layer Above" | "Insert Layer Below" => {
                let at = if op == "Insert Layer Above" { i } else { i + 1 };
                let opposite = rows.len() - at;
                let mut next = rows.clone();
                for index in 0..if sym { 2 } else { 1 } {
                    let Some(mut foil) = self.protected.next(&next) else {
                        self.error = BOUND.into();
                        return;
                    };
                    foil.dielectric_um = eda_model::Microns::whole(200);
                    next.insert(
                        if !sym {
                            at
                        } else if index == 1 {
                            at.min(opposite)
                        } else {
                            at.max(opposite)
                        },
                        foil,
                    );
                }
                if sym {
                    let upper = at.min(opposite);
                    swap_gap(&mut next, upper - 1, upper);
                }
                *rows = next;
                self.selected = Role::Foil(if sym && at > opposite { at + 1 } else { at });
            }
            "Delete Layer" => {
                let mut indexes = vec![i];
                if sym {
                    indexes.push(last - i);
                    indexes.sort();
                    swap_gap(rows, indexes[0] - 1, indexes[0]);
                }
                for idx in indexes.into_iter().rev() {
                    let r = rows.remove(idx);
                    self.draft.details.foils.remove(&r.layer.key());
                }
                self.selected = Role::Foil(0);
            }
            _ => {
                let j = if op == "Layer Up" { i - 1 } else { i + 1 };
                rows.swap(i, j);
                self.selected = Role::Foil(j);
            }
        }
    }
    fn material(&mut self, ui: &mut egui::Ui, r: Role) {
        let mut name = self.draft.material(r);
        ui.horizontal(|ui| {
            let field = ui.add_sized([112., 20.], egui::TextEdit::singleline(&mut name));
            if field.has_focus() {
                self.selected = r;
            }
            if field.changed() {
                self.draft.assign(r, name.clone());
                self.draft.pair(r);
            }
            if ui.button("…").on_hover_text("Select Material").clicked() {
                self.selected = r;
                self.ask(Dialog::Material(r, name))
            }
        });
    }
    fn numeric(&mut self, ui: &mut egui::Ui, r: Role, dk: bool) {
        let i = r.index();
        let gap = matches!(r, Role::Gap(_));
        let row = &mut self.draft.rows[i];
        let mask = if let Role::Mask(k) = r { Some(k) } else { None };
        let value = if let Some(k) = mask {
            self.draft.details.masks[k]
                .thickness_um
                .map_or(-1., eda_model::Microns::um)
        } else if dk {
            f64::from(row.dk_milli)
        } else if gap {
            row.dielectric_um.um()
        } else {
            row.copper_um.um()
        };
        let key = (mask.map_or(2 * i + usize::from(gap), |k| 128 + k), dk);
        let scale = native_scale(self.unit, dk);
        let id = ui.make_persistent_id((key, self.unit));
        let formatted = || {
            if value < 0. {
                return String::new();
            }
            format!("{:.7}", value / scale)
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        };
        let mut text = self
            .draft
            .invalid
            .get(&key)
            .cloned()
            .or_else(|| {
                ui.memory(|m| m.has_focus(id))
                    .then(|| ui.data(|d| d.get_temp::<String>(id)))
                    .flatten()
            })
            .unwrap_or_else(formatted);
        let mut edit = egui::TextEdit::singleline(&mut text)
            .id(id)
            .desired_width(85.);
        if self.draft.invalid.contains_key(&key) {
            edit = edit.text_color(ui.visuals().error_fg_color)
        }
        let f = ui.add_sized([102., 20.], edit);
        if f.has_focus() {
            self.selected = r;
            ui.data_mut(|d| d.insert_temp(id, text.clone()));
        }
        if f.changed() {
            if let Some(k) = mask
                && text.trim().is_empty()
            {
                self.draft.details.masks[k].thickness_um = None;
                self.draft.invalid.remove(&key);
                self.draft.pair(r);
                return;
            }
            if let Some(n) = text
                .trim()
                .parse::<f64>()
                .ok()
                .map(|v| (v * scale * if dk { 1. } else { 1000. }).round())
                .filter(|n| {
                    if dk {
                        (1000.0..=100000.).contains(n)
                    } else {
                        (1.0..=50_000_000.).contains(n) || mask.is_some() && *n == 0.
                    }
                })
            {
                if dk {
                    row.dk_milli = n as u32;
                } else {
                    let thickness = eda_model::Microns::from_nm(n as u64).unwrap();
                    if let Some(k) = mask {
                        self.draft.details.masks[k].thickness_um = Some(thickness);
                    } else if gap {
                        row.dielectric_um = thickness;
                    } else {
                        row.copper_um = thickness;
                    }
                }
                self.draft.invalid.remove(&key);
                self.draft.pair(r);
            } else {
                self.draft.invalid.insert(key, text);
            }
        }
    }
    fn row(&mut self, ui: &mut egui::Ui, s: &ProjectState, r: Role, panel: bool) {
        let i = r.index();
        if i >= self.draft.rows.len() || matches!(r, Role::Gap(_)) && i + 1 == self.draft.rows.len()
        {
            return;
        }
        let label = match r {
            Role::Mask(0) => "Top Solder Mask".into(),
            Role::Mask(_) => "Bottom Solder Mask".into(),
            Role::Gap(_) => format!("Gap below L{}", i + 1),
            _ => format!("L{} Copper", i + 1),
        };
        let color = section::color(r, &self.draft.rows);
        let sel = ui.selectable_label(
            self.selected == r,
            egui::RichText::new(label)
                .background_color(color)
                .color(Color32::WHITE),
        );
        if sel.clicked() || sel.secondary_clicked() {
            self.selected = r
        }
        if panel {
            ui.end_row();
            ui.label("Name");
        }
        if matches!(r, Role::Foil(_)) {
            let name = ui.add_sized(
                [136., 20.],
                egui::TextEdit::singleline(&mut self.draft.rows[i].name),
            );
            if name.has_focus() {
                self.selected = r;
            }
        } else {
            ui.label("–");
        }
        if panel {
            ui.end_row();
            ui.label(UNITS[self.unit].0);
        }
        self.numeric(ui, r, false);
        if panel {
            ui.end_row();
            ui.label("Material");
        }
        self.material(ui, r);
        if panel {
            ui.end_row();
        }
        if matches!(r, Role::Gap(_)) {
            if panel {
                ui.label("Dk");
            }
            self.numeric(ui, r, true)
        } else if let Role::Foil(k) = r
            && k > 0
            && k + 1 < self.draft.rows.len()
        {
            if panel {
                ui.label("Function");
            }
            let row = &mut self.draft.rows[k];
            egui::ComboBox::from_id_salt(("plane", k))
                .selected_text(if row.plane.is_some() {
                    fixed::label(s, row.plane)
                } else {
                    "Signal"
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut row.plane, None, "Signal");
                    for n in &s.pcb.nets {
                        ui.selectable_value(
                            &mut row.plane,
                            Some(n.id),
                            format!("Plane · {}", n.name),
                        );
                    }
                });
        } else {
            ui.label("–");
        }
        ui.end_row();
        sel.context_menu(|ui| self.controls(ui, true));
    }
    pub(super) fn grid(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        if self.implicit && self.effective != 1.6 {
            ui.label("Implicit stack · provisional foil and gap values. Mechanical thickness governs until confirmed.");
        }
        ui.label("Thickness excludes masks and overlays. Labels do not set physical values.");
        ui.horizontal_wrapped(|ui| {
            ui.label("Surface finish");
            egui::ComboBox::from_id_salt("board_finish")
                .selected_text(if self.draft.details.finish.is_empty() {
                    "Unspecified"
                } else {
                    &self.draft.details.finish
                })
                .show_ui(ui, |ui| {
                    for value in [
                        "",
                        "None",
                        "ENIG",
                        "HASL",
                        "Lead-free HASL",
                        "OSP",
                        "Immersion tin",
                        "Immersion silver",
                        "Hard gold",
                    ] {
                        ui.selectable_value(
                            &mut self.draft.details.finish,
                            value.to_owned(),
                            if value.is_empty() {
                                "Unspecified"
                            } else {
                                value
                            },
                        );
                    }
                });
            ui.label("Fabrication instruction only");
        });
        if let Some(source) = &self.draft.details.source {
            ui.collapsing("Original KiCad stack and process · read only",|ui|{
                ui.strong("Source order and values before mapping and edits. Use the current grid for manufacture.");
                for row in source.summary(){ui.label(row);}
            });
        }
        egui::Grid::new("stack-grid")
            .min_col_width(105.)
            .striped(true)
            .show(ui, |ui| {
                for t in [
                    "Layer",
                    "Name",
                    UNITS[self.unit].0,
                    "Material",
                    "Dk / Signal / plane",
                ] {
                    ui.strong(t);
                }
                ui.end_row();
                for t in ["Top Overlay", "Top Paste"] {
                    ui.label(t);
                    ui.end_row();
                }
                self.row(ui, s, Role::Mask(0), false);
                for i in 0..self.draft.rows.len() {
                    self.row(ui, s, Role::Foil(i), false);
                    if i + 1 < self.draft.rows.len() {
                        self.row(ui, s, Role::Gap(i), false);
                    }
                }
                self.row(ui, s, Role::Mask(1), false);
                for t in ["Bottom Paste", "Bottom Overlay"] {
                    ui.label(t);
                    ui.end_row();
                }
            });
    }
    pub(super) fn properties(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        ui.heading("Board");
        ui.label(self.summary());
        let mut sym = self.draft.details.symmetry;
        let even = self.draft.rows.len().is_multiple_of(2);
        if !even {
            ui.label("Stack Symmetry requires an even copper count.");
        }
        if ui
            .add_enabled(
                even && self.draft.invalid.is_empty(),
                egui::Checkbox::new(&mut sym, "Stack Symmetry"),
            )
            .changed()
        {
            if sym && !self.draft.details.mismatch(&self.draft.rows).is_empty() {
                self.ask(Dialog::Mirror)
            } else {
                self.draft.details.symmetry = sym
            }
        }
        ui.separator();
        if self.tab == 1 {
            if let Some((i, k)) = self.via {
                type_properties(ui, self, i, k);
            } else {
                ui.label("Select a via type to edit its span.");
            }
            return;
        }
        egui::Grid::new("stack-properties").show(ui, |ui| self.row(ui, s, self.selected, true));
    }
    pub(super) fn modal(&mut self, ctx: &egui::Context) -> bool {
        let Some(mut pending) = self.take_decision() else {
            return false;
        };
        let before = self.draft.clone();
        let mut close = false;
        let mut reload = false;
        let response = surface::dialog(ctx, "stack-decision").show(ctx, |ui| {
            match &mut pending.dialog {
                Dialog::Reload => {
                    ui.heading("Discard draft and reload this PCB?");
                    if ui.button("Discard and Reload").clicked() {
                        reload = true;
                        close = true
                    }
                }
                Dialog::Mirror => {
                    ui.heading("Stack Symmetry");
                    for pair in self.draft.details.mismatch(&self.draft.rows) {
                        ui.label(pair);
                    }
                    for (name, down) in [
                        ("Mirror top half down", true),
                        ("Mirror bottom half up", false),
                    ] {
                        if ui.button(name).clicked() {
                            self.draft.reflect(down);
                            close = true;
                        }
                    }
                    for name in ["Mirror whole stack down", "Mirror whole stack up"] {
                        ui.add_enabled(false, egui::Button::new(name));
                    }
                    ui.label("Replication requires a new central gap and remapped layer IDs.");
                }
                Dialog::Material(r, text) => {
                    ui.heading("Select Material");
                    ui.label("Local labels only · dimensions and Dk unchanged");
                    let mut names = vec![r.example().to_owned()];
                    for i in 0..self.draft.rows.len() {
                        let role = match r {
                            Role::Mask(_) => Role::Mask(i.min(1)),
                            Role::Gap(_) if i + 1 == self.draft.rows.len() => continue,
                            Role::Gap(_) => Role::Gap(i),
                            _ => Role::Foil(i),
                        };
                        let m = self.draft.material(role);
                        if !m.is_empty() && !names.contains(&m) {
                            names.push(m)
                        }
                    }
                    for name in names {
                        ui.selectable_value(text, name.clone(), name);
                    }
                    ui.text_edit_singleline(text);
                    if ui
                        .add_enabled(!text.trim().is_empty(), egui::Button::new("OK"))
                        .clicked()
                    {
                        self.draft.assign(*r, text.clone());
                        self.draft.pair(*r);
                        close = true;
                    }
                }
            }
            if ui.button("Cancel").clicked() {
                close = true
            }
        });
        if !close && !response.should_close() {
            self.dialog = Some(pending)
        }
        self.record(before);
        reload
    }
}
fn swap_gap(rows: &mut [StackLayer], i: usize, j: usize) {
    let (a, b) = rows.split_at_mut(j);
    let (a, b) = (&mut a[i], &mut b[0]);
    std::mem::swap(&mut a.material, &mut b.material);
    std::mem::swap(&mut a.dk_milli, &mut b.dk_milli);
    std::mem::swap(&mut a.dielectric_um, &mut b.dielectric_um);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stackup_modal_freezes_history_and_rejects_stale_targets() {
        let mut e = Editor::default();
        e.draft.rows = preset(4);
        let old = e.draft.clone();
        e.alter("Add Layer", 0);
        e.record(old.clone());
        e.ask(Dialog::Material(Role::Foil(4), "CF-004".into()));
        e.history(false);
        assert_eq!(e.draft.rows.len(), 5);
        e.draft = old;
        assert!(e.take_decision().is_none());
        assert!(!e.error.is_empty());
        e.ask(Dialog::Material(Role::Gap(2), "Core-043".into()));
        e.draft.rows.swap(1, 2);
        assert!(e.take_decision().is_none());
    }
    #[test]
    fn stackup_preset_keeps_occupied_through_definition_and_plane() -> anyhow::Result<()> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj");
        let mut engine = eda_engine::Engine::new(eda_format::project_io::load_project(&path)?);
        assert!(engine.snapshot().pcb.vias.iter().any(|v| v.layer_mask == 3));
        let mut d = Draft {
            rows: preset(2),
            ..Default::default()
        };
        let through = ViaType {
            end: Layer::BottomCopper,
            micro: false,
            lands_um: vec![(Layer::TopCopper, 900)],
        };
        d.rows[0].via_types.push(through.clone());
        // A new override cannot resize already placed vias. Start the preset
        // check from an authored board with that override already present.
        assert!(
            engine
                .execute(
                    engine.revision(),
                    Command::SetStack {
                        stack: d.rows.clone()
                    }
                )
                .is_err()
        );
        let mut authored = engine.snapshot().clone();
        authored.pcb.board.stack = d.rows.clone();
        let mut engine = eda_engine::Engine::new(authored);
        d.rows = d.preset_rows(4).unwrap();
        engine.execute(
            engine.revision(),
            Command::SetStack {
                stack: d.rows.clone(),
            },
        )?;
        assert_eq!(engine.snapshot().pcb.board.via_type(3), Some(&through));
        d.rows[1].plane = Some(engine.snapshot().pcb.nets[0].id);
        d.rows[0].via_types[0].lands_um.push((Layer::Inner(1), 950));
        assert_eq!(d.preset_rows(4).unwrap(), d.rows);
        assert!(d.preset_rows(2).is_none());
        d.rows[1].plane = None;
        assert!(d.preset_rows(2).is_none());
        d.rows[0].via_types.clear();
        d.rows[1].via_types.push(ViaType {
            lands_um: vec![],
            ..through
        });
        assert!(d.preset_rows(6).is_none());
        Ok(())
    }
    #[test]
    fn stackup_native_dk_scale_is_independent_of_length_unit() {
        for i in 0..4 {
            assert_eq!(4200. / native_scale(i, true), 4.2);
            assert_eq!((4.35 * native_scale(i, true)).round(), 4350.);
        }
    }
    #[test]
    fn stackup_reflection_keeps_central_gap_and_distinct_foil_ids() {
        let mut d = Draft {
            rows: preset(4),
            ..Default::default()
        };
        d.rows[1].material = "center".into();
        d.rows[0].dielectric_um = eda_model::Microns::whole(230);
        d.rows[2].dielectric_um = eda_model::Microns::whole(270);
        d.rows[3].copper_um = eda_model::Microns::whole(18);
        d.assign(Role::Mask(0), "SM-001".into());
        d.assign(Role::Foil(0), "CF-004".into());
        let mut up = d.clone();
        d.reflect(true);
        up.reflect(false);
        assert_eq!(up.rows[0].dielectric_um, eda_model::Microns::whole(270));
        assert_eq!(d.rows[2].dielectric_um, eda_model::Microns::whole(230));
        assert_eq!(up.rows[0].copper_um, eda_model::Microns::whole(18));
        assert_eq!(d.rows[3].copper_um, eda_model::Microns::whole(35));
        assert_eq!(d.material(Role::Mask(1)), "SM-001");
        assert_eq!(d.material(Role::Foil(3)), "CF-004");
        for draft in [up, d] {
            assert_eq!(draft.rows[1].material, "center");
            assert!(draft.details.mismatch(&draft.rows).is_empty());
            assert_eq!(draft.rows[3].layer, Layer::BottomCopper);
        }
    }
    #[test]
    fn stackup_insert_next_to_inner_and_mirror_via_by_physical_position() {
        let mut e = Editor::default();
        e.draft.rows = preset(4);
        e.draft.rows.swap(1, 2);
        let old = e.draft.rows.clone();
        e.alter("Insert Layer Below", 1);
        assert_eq!(e.draft.rows[1], old[1]);
        assert_eq!(e.draft.rows[3], old[2]);
        assert_eq!(
            e.draft.rows[2].dielectric_um,
            eda_model::Microns::whole(200)
        );
        e.alter("Delete Layer", 2);
        assert_eq!(e.draft.rows, old);
        let v = ViaType {
            end: old[1].layer,
            micro: true,
            lands_um: vec![(old[1].layer, 650)],
        };
        let (first, other) = mirrored(&old, 0, &v).unwrap();
        assert_eq!(first, 2);
        assert_eq!(other.end, Layer::BottomCopper);
        assert_eq!(other.lands_um, [(old[2].layer, 650)]);
        e.draft.rows[first].via_types.push(other);
        assert!(mirrored(&e.draft.rows, 0, &v).is_none());
        assert!(
            mirrored(
                &old,
                1,
                &ViaType {
                    end: old[2].layer,
                    ..v
                }
            )
            .is_none()
        );
    }
    #[test]
    fn stackup_paired_add_delete_preserves_center_and_undo() {
        let mut e = Editor::default();
        e.draft.rows = preset(2);
        e.draft.details.symmetry = true;
        e.draft.rows[0].material = "Core-043".into();
        let before = e.draft.clone();
        e.alter("Add Layer", 0);
        e.record(before.clone());
        assert_eq!(e.draft.rows[1].material, "Core-043");
        assert!(e.draft.details.mismatch(&e.draft.rows).is_empty());
        e.history(false);
        assert!(e.draft == before);
        e.history(true);
        e.alter("Delete Layer", 2);
        assert!(e.draft == before);
        for _ in 0..12 {
            e.cycle()
        }
        assert!(e.draft == before);
    }
}
