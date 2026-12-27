use super::*;
use crate::desktop::surface;

#[derive(Clone, Copy, PartialEq, Default)]
enum Destination {
    #[default]
    Component,
    Pad,
    Net,
    String,
    Error,
    Location,
}

#[derive(Default)]
pub(super) struct Jump {
    pub(super) open: bool,
    mode: Destination,
    query: String,
    mask: bool,
    coords: [String; 4],
    mils: bool,
    focus: bool,
    error: String,
    pub(super) cursor: Option<(Tab, Point)>,
    origin: Point,
    physical: bool,
    messages: Vec<(Id, Option<Id>)>,
    message_revision: Option<ProjectRevision>,
    index: usize,
    selection: Option<(Tab, Vec<Id>, usize)>,
}

fn matches_mask(name: &str, pattern: &str) -> bool {
    let chars: Vec<_> = name.chars().collect();
    let mut matched = vec![false; chars.len() + 1];
    matched[0] = true;
    for token in pattern.chars() {
        if token == '*' {
            for i in 1..matched.len() {
                matched[i] |= matched[i - 1];
            }
        } else {
            for i in (1..matched.len()).rev() {
                matched[i] =
                    matched[i - 1] && (token == '?' || token.eq_ignore_ascii_case(&chars[i - 1]));
            }
            matched[0] = false;
        }
    }
    matched[chars.len()]
}

impl Jump {
    fn point(&self) -> Option<Point> {
        let length = |value: &str| {
            eda_model::units::parse_length(
                value,
                if self.mils {
                    Unit::Mil
                } else {
                    Unit::Millimeter
                },
            )
            .ok()
        };
        let axis = |i: usize| {
            let delta = self.coords[i + 2].trim();
            let value = length(&self.coords[i])?.checked_add(if delta.is_empty() {
                0
            } else {
                length(delta)?
            })?;
            // Stay clear of overflow during snapping and grid drawing.
            (value.unsigned_abs() < i64::MAX as u64 / 2).then_some(value)
        };
        Some(Point::new(axis(0)?, axis(1)?))
    }
}

impl DesktopApp {
    fn jump_point(&self) -> Option<Point> {
        self.jump_marker
            .filter(|v| v.0 == self.tab)
            .or_else(|| self.jump.cursor.filter(|v| v.0 == self.tab))
            .map(|v| v.1)
    }
    fn marks(&self) -> [Option<Point>; 10] {
        if self.tab == Tab::Pcb {
            self.state.as_ref().and_then(|s| s.pcb.board.location_marks)
        } else {
            self.documents.marks.get(&self.tab).copied()
        }
        .unwrap_or_default()
    }
    fn mark(&mut self, slot: usize, set: bool) {
        if !set {
            if let Some(p) = self.marks()[slot] {
                self.locate_point(p)
            } else {
                self.status = format!("Location Mark {slot} is empty")
            }
        } else if let Some(position) = self.jump_point() {
            if self.tab == Tab::Pcb {
                if self.snapshot_busy() || self.placement_paused {
                    self.status = "Finish the active edit before setting a board mark".into();
                    return;
                }
                if !self.execute_result(Command::SetLocationMark {
                    slot: slot as u8,
                    position,
                }) {
                    return;
                }
            } else {
                self.documents.marks.entry(self.tab).or_default()[slot] = Some(position)
            }
            self.jump.open = false;
            self.status = format!("Set Location Mark {slot} · {}", point_label(position));
        } else {
            self.status = "Point at a location in the document first".into()
        }
    }
    fn locate_point(&mut self, p: Point) {
        if let Err(msg) = self.jump_to(None, Some(p), self.tab.is_schematic()) {
            self.jump.error = msg.into();
            self.status = msg.into()
        } else {
            self.jump.open = false;
            self.status = format!("Jump · {}", point_label(p))
        }
    }
    pub(super) fn jump_origin(&mut self) {
        let y = if self.tab.is_schematic() {
            self.state
                .as_ref()
                .and_then(|s| s.schematic.sheets.first())
                .map_or(0, |p| p.height)
        } else {
            0
        };
        self.locate_point(Point::new(0, y))
    }
    fn jump_selection(&mut self) {
        if let (Some(s), Some(rev)) = (&self.state, self.revision) {
            self.object_list.update(s, rev, self.tab);
            let ids = self.selection.in_pick_order();
            let index = self
                .jump
                .selection
                .as_ref()
                .filter(|(t, old, _)| *t == self.tab && old == &ids)
                .map_or(0, |v| v.2);
            for n in 0..ids.len() {
                let i = (index + n) % ids.len();
                let id = ids[i];
                if let Some(p) = self
                    .object_list
                    .rows
                    .iter()
                    .find(|r| r.id == id)
                    .map(|r| r.at)
                    .or_else(|| object_position(s, self.tab, id))
                {
                    self.jump.selection = Some((self.tab, ids.clone(), i + 1));
                    self.locate_point(p);
                    return;
                }
            }
        }
        self.status = "No selected objects on this document".into();
        self.jump.error = self.status.clone()
    }
    fn jump_actions(&mut self, ui: &mut egui::Ui) {
        let pcb = self.tab == Tab::Pcb;
        if ui
            .button(if pcb {
                "Absolute Origin"
            } else {
                "Origin     Ctrl+Home"
            })
            .clicked()
        {
            self.jump_origin();
            ui.close()
        }
        if pcb && ui.button("User Origin").clicked() {
            self.locate_point(self.pcb_ui.origin);
            ui.close()
        }
        if ui.button("Selection").clicked() {
            self.jump_selection();
            ui.close()
        }
        for set in [true, false] {
            ui.menu_button(
                if set {
                    "Set Location Marks"
                } else {
                    "Location Marks"
                },
                |ui| {
                    for (slot, p) in self.marks().into_iter().enumerate() {
                        if ui
                            .button(format!(
                                "{slot}     {}",
                                p.map_or_else(|| "Empty".into(), point_label)
                            ))
                            .clicked()
                        {
                            self.mark(slot, set);
                            if self.jump.open {
                                self.jump.error = self.status.clone()
                            }
                            ui.close()
                        }
                    }
                },
            );
        }
    }
    pub(super) fn jump_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Jump", |ui| {
            for (mode, label) in destinations(self.tab == Tab::Pcb) {
                if ui.button(label).clicked() {
                    self.open_jump();
                    self.jump.mode = mode;
                    ui.close()
                }
            }
            self.jump_actions(ui);
        });
    }
    pub(super) fn open_jump(&mut self) {
        self.jump = Jump {
            open: true,
            focus: true,
            origin: self.jump_point().unwrap_or_default(),
            cursor: self.jump.cursor,
            selection: self.jump.selection.take(),
            index: self.jump.index,
            message_revision: self.jump.message_revision,
            messages: std::mem::take(&mut self.jump.messages),
            ..Default::default()
        };
    }
    pub(super) fn virtual_cursor(&mut self, ui: &egui::Ui, view: &View) -> Option<Pos2> {
        if (self.tab.is_schematic() || self.tab == Tab::Pcb)
            && !self.placement_paused
            && !ui.ctx().egui_wants_keyboard_input()
            && !egui::Popup::is_any_open(ui.ctx())
        {
            let arrow = ui.input(|i| {
                if i.modifiers.ctrl || i.modifiers.alt {
                    return None;
                }
                let step = grid_native_step(self.grid) * if i.modifiers.shift { 10 } else { 1 };
                use egui::Key::*;
                [
                    (ArrowLeft, -step, 0),
                    (ArrowRight, step, 0),
                    (ArrowUp, 0, -step),
                    (ArrowDown, 0, step),
                ]
                .into_iter()
                .find(|(k, ..)| i.key_pressed(*k))
            });
            if let Some((_, x, y)) = arrow
                && let Some(p) = self
                    .jump_marker
                    .filter(|(tab, _)| *tab == self.tab)
                    .map(|(_, p)| p)
                    .or_else(|| {
                        ui.input(|i| i.pointer.hover_pos())
                            .filter(|p| view.rect.contains(*p))
                            .map(|p| view.native(p, self.grid))
                    })
            {
                let next = Point::new(
                    p.x.saturating_add(x),
                    p.y.saturating_add(if self.tab == Tab::Pcb { -y } else { y }),
                );
                self.jump_marker = Some((self.tab, next));
                if !view.rect.contains(view.screen(next)) {
                    self.focused = self.jump_marker;
                }
                return Some(view.screen(next));
            }
        }
        let (tab, p) = self.jump_marker?;
        if tab != self.tab {
            return None;
        }
        if ui.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::PointerMoved(_)))
        }) {
            self.jump_marker = None;
            return None;
        }
        Some(view.screen(p))
    }
    fn jump_rows(&self) -> Vec<Target> {
        let Some(s) = &self.state else { return vec![] };
        let pcb = &s.pcb;
        match self.jump.mode {
            Destination::Error => {
                return self
                    .jump_errors()
                    .into_iter()
                    .map(|(name, p)| Target::point(name, p))
                    .collect();
            }
            Destination::Net => {
                return pcb
                    .nets
                    .iter()
                    .map(|n| Target {
                        name: n.name.clone(),
                        net: Some(n.id),
                        ..Default::default()
                    })
                    .collect();
            }
            Destination::String => return string_targets(s),
            Destination::Pad => {
                return pcb
                    .pads
                    .iter()
                    .filter_map(|pad| {
                        let c = pcb.components.iter().find(|c| c.id == pad.component_id)?;
                        Some(Target::object(
                            format!("{}-{}", c.designator, pad.number),
                            pad.id,
                        ))
                    })
                    .collect();
            }
            _ if self.tab == Tab::Pcb => {
                return pcb
                    .components
                    .iter()
                    .map(|c| Target::object(c.designator.clone(), c.id))
                    .collect();
            }
            _ => {}
        }
        let sch = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&s.schematic);
        let mut packages = std::collections::BTreeMap::new();
        let mut rows = vec![];
        for (part, package, tab, name) in eda_engine::channels::physical_occurrences(sch) {
            if !self.jump.physical && tab.is_some() && package != part.physical_id() {
                continue;
            }
            let tab = tab.filter(|_| self.jump.physical && sch.repeated(part.sheet_id));
            let sym = s
                .symbols
                .symbols
                .iter()
                .find(|sym| sym.id == part.symbol_id && sym.unit.is_some());
            packages
                .entry((name.clone(), package, tab))
                .or_insert_with(Vec::new)
                .push((sym.and_then(|s| s.unit).map_or(0, |u| u.number), part.id));
            if let Some(sym) = sym {
                for numeric in [false, true] {
                    rows.push(Target {
                        name: sym.shown_designator(&name, numeric),
                        parts: vec![(part.id, tab)],
                        ..Default::default()
                    })
                }
            }
        }
        packages
            .into_iter()
            .map(|((name, _, tab), mut parts)| {
                parts.sort();
                Target {
                    name,
                    parts: parts.into_iter().map(|(_, id)| (id, tab)).collect(),
                    ..Default::default()
                }
            })
            .chain(rows)
            .collect()
    }
    pub(super) fn jump_to(
        &mut self,
        id: Option<Id>,
        location: Option<Point>,
        schematic: bool,
    ) -> Result<(), &'static str> {
        let state = self.state.as_ref().ok_or("Document unavailable")?;
        let (tab, p) = if let Some(id) = id {
            if schematic {
                let sch = self
                    .documents
                    .full_schematic
                    .as_ref()
                    .unwrap_or(&state.schematic);
                let c = sch
                    .components
                    .iter()
                    .find(|c| c.id == id)
                    .ok_or("Component no longer available")?;
                (self.tab_for_object(id), c.position)
            } else {
                (
                    Tab::Pcb,
                    object_position(state, Tab::Pcb, id).ok_or("Object no longer available")?,
                )
            }
        } else {
            (self.tab, location.ok_or("Invalid location")?)
        };
        let busy = self.snapshot_busy()
            || self.block_editor.busy()
            || self.drawing.busy()
            || self.placement_paused
            || self.polygon_active()
            || self.graphics.busy();
        let dirty = self.directive.pending()
            || self.selection.pending_edit()
            || self.list_pending()
            || self.label_draft.as_ref().is_some_and(|d| d.pending_edit())
            || self.component_draft.as_ref().is_some_and(|d| {
                state
                    .schematic
                    .components
                    .iter()
                    .find(|c| c.id == d.id)
                    .is_some_and(|c| {
                        d.designator != c.designator
                            || d.value != c.value
                            || d.footprint_id != c.footprint_id
                    })
            })
            || self
                .position_draft
                .as_ref()
                .is_some_and(placement::PositionDraft::pending_edit)
            || self
                .via_draft
                .as_ref()
                .is_some_and(placement::ViaDraft::pending_edit)
            || self
                .pad_masks
                .as_ref()
                .is_some_and(pad_masks::PadMasks::pending_edit);
        if dirty || (tab != self.tab && busy) {
            return Err("Finish or cancel the current edit before switching targets");
        }
        if self.tab != tab {
            self.select_tab(tab);
            if self.tab != tab {
                return Err("Cannot activate this document");
            }
        }
        if !busy && id.is_some() {
            self.selection.replace(id);
        }
        self.focused = Some((tab, p));
        self.jump_marker = Some((tab, p));
        Ok(())
    }
    pub(super) fn jump_messages(&mut self, ui: &mut egui::Ui) {
        if self.jump.messages.is_empty() {
            return;
        }
        if self.jump.message_revision != self.revision {
            ui.weak("Design changed · repeat Jump to Component");
            return;
        }
        let Some(state) = &self.state else { return };
        let sch = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&state.schematic);
        let mut target = None;
        egui::ScrollArea::vertical()
            .id_salt("jump_units")
            .max_height(96.)
            .show(ui, |ui| {
                for (index, &(id, instance)) in self.jump.messages.iter().enumerate() {
                    let Some(c) = sch.components.iter().find(|c| c.id == id) else {
                        continue;
                    };
                    let Some((_, _, _, physical)) = eda_engine::channels::physical_occurrences(sch)
                        .find(|(p, package, tab, _)| {
                            p.id == id
                                && instance.map_or(*package == p.physical_id(), |i| Some(i) == *tab)
                        })
                    else {
                        continue;
                    };
                    let name = state
                        .symbols
                        .symbols
                        .iter()
                        .find(|s| s.id == c.symbol_id)
                        .map_or_else(
                            || physical.clone(),
                            |s| s.shown_designator(&physical, self.preferences.numeric_unit_suffix),
                        );
                    if ui
                        .selectable_label(
                            self.selection.contains(id)
                                && self.documents.hierarchy.compiled == instance,
                            format!(
                                "Jump · {name} · {}",
                                self.document_name(self.tab_for_object(id))
                            ),
                        )
                        .double_clicked()
                    {
                        target = Some(index);
                    }
                }
            });
        if self.jump.messages.len() > 1 {
            ui.horizontal(|ui| {
                ui.label("Find Text – Jump");
                let n = self.jump.messages.len();
                if ui.button("<").clicked() {
                    target = Some((self.jump.index + n - 1) % n)
                }
                if ui.button(">").clicked() {
                    target = Some((self.jump.index + 1) % n)
                }
            });
        }
        if let Some(index) = target {
            let (id, tab) = self.jump.messages[index];
            match self.jump_part(id, tab) {
                Ok(()) => self.jump.index = index,
                Err(msg) => self.status = msg.into(),
            }
        }
    }
    fn jump_part(&mut self, id: Id, tab: Option<Id>) -> Result<(), &'static str> {
        if let Some(t) = tab {
            let s = self.state.as_ref().ok_or("Document unavailable")?;
            let sch = self
                .documents
                .full_schematic
                .as_ref()
                .unwrap_or(&s.schematic);
            if !eda_engine::channels::physical_occurrences(sch)
                .any(|(c, _, v, _)| c.id == id && v == Some(t))
            {
                return Err("Occurrence unavailable");
            }
        }
        if self.snapshot_busy() && self.documents.hierarchy.compiled != tab {
            return Err("Finish this edit before switching occurrences");
        }
        self.jump_to(Some(id), None, true)?;
        self.set_hierarchy_channel(tab);
        Ok(())
    }
    fn jump_target(&mut self, t: Target) -> Result<(), &'static str> {
        if let Some(net) = t.net {
            let p = nearest(
                self.state.as_ref().ok_or("Document unavailable")?,
                net,
                self.jump.origin,
            )
            .ok_or("No placed objects on this net")?;
            return self.jump_to(None, Some(p), false);
        }
        if self.tab.is_schematic()
            && let Some(&(id, tab)) = t.parts.first()
        {
            self.jump_part(id, tab)?;
            self.jump.message_revision = self.revision;
            self.jump.messages = t.parts;
            self.jump.index = 0;
            self.reveal(PanelTab::Messages);
            return Ok(());
        }
        self.jump_to(t.parts.first().map(|v| v.0), t.point, false)
    }
    pub(super) fn jump_dialog(&mut self, ctx: &egui::Context) {
        if !self.jump.open {
            return;
        }
        let pcb = self.tab == Tab::Pcb;
        let mut destination = None;
        let dialog = surface::dialog(ctx, "jump_destination").show(ctx, |ui| {
            let title = match (self.jump.mask, self.jump.mode) {
                (true, Destination::Net) => "Nets Loaded",
                (true, Destination::String) => "Strings",
                (true, Destination::Pad) => "Pads",
                (true, _) => "Components Placed",
                _ => "Jump",
            };
            ui.set_height((ctx.content_rect().height() - 110.).clamp(100., 395.));
            surface::title(ui, title, surface::Size::Form);
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 110.).max(100.))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (mode, label) in destinations(pcb) {
                            if ui
                                .selectable_value(&mut self.jump.mode, mode, label)
                                .clicked()
                            {
                                self.jump.focus = true;
                                self.jump.query.clear();
                                self.jump.mask = false;
                                self.jump.error.clear()
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| self.jump_actions(ui));
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if self.jump.mode == Destination::Location {
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut self.jump.mils, false, "mm");
                            ui.radio_value(&mut self.jump.mils, true, "mil");
                        });
                        for (i, label) in ["X", "Y", "Delta X", "Delta Y"]
                            .iter()
                            .enumerate()
                            .take(if pcb { 4 } else { 2 })
                        {
                            ui.label(*label);
                            let edit = ui.text_edit_singleline(&mut self.jump.coords[i]);
                            if std::mem::take(&mut self.jump.focus) {
                                edit.request_focus()
                            }
                            if edit.changed() {
                                self.jump.error.clear()
                            }
                        }
                        if ui.button("Jump to Location").clicked() || enter {
                            if let Some(p) = self.jump.point() {
                                destination = Some(Target::point(String::new(), p))
                            } else {
                                self.jump.error = "Enter valid X, Y and optional offsets".into()
                            }
                        }
                    } else {
                        ui.label(if self.jump.mask {
                            "Mask (* and ?)"
                        } else {
                            match self.jump.mode {
                                Destination::Net => "Net name or ?",
                                Destination::String => "String or ?",
                                Destination::Pad => "Component-Pad",
                                Destination::Error => "Error Marker",
                                _ => "Component designator",
                            }
                        });
                        let edit = ui.text_edit_singleline(&mut self.jump.query);
                        if std::mem::take(&mut self.jump.focus) {
                            edit.request_focus()
                        }
                        if edit.changed() {
                            self.jump.error.clear()
                        }
                        if !pcb && ui.checkbox(&mut self.jump.physical, "Physical").changed() {
                            self.jump.error.clear()
                        }
                        let query = self.jump.query.trim();
                        let mut rows = self.jump_rows();
                        let mask =
                            self.jump.mask || (pcb && query != "?" && query.contains(['?', '*']));
                        rows.retain(|r| {
                            query.is_empty()
                                || if mask {
                                    matches_mask(&r.name, query)
                                } else {
                                    query == "?"
                                        || r.name.to_lowercase().contains(&query.to_lowercase())
                                }
                        });
                        rows.sort_by(|a, b| a.name.cmp(&b.name));
                        if rows.is_empty() {
                            ui.label("No matching object");
                        }
                        if !matches!(self.jump.mode, Destination::String | Destination::Net)
                            || self.jump.mask
                            || !query.is_empty()
                        {
                            egui::ScrollArea::vertical()
                                .id_salt("targets")
                                .max_height(155.)
                                .show(ui, |ui| {
                                    for r in &rows {
                                        let label = if let Some(p) = r.point {
                                            format!("{} · {}", r.name, point_label(p))
                                        } else if pcb {
                                            r.name.clone()
                                        } else {
                                            format!(
                                                "{} · {}",
                                                r.name,
                                                self.document_name(
                                                    self.tab_for_object(r.parts[0].0)
                                                )
                                            )
                                        };
                                        if ui.selectable_label(false, label).clicked() {
                                            destination = Some(r.clone())
                                        }
                                    }
                                });
                        }
                        if ui.button("OK").clicked() || enter {
                            if pcb && query == "?" && !self.jump.mask {
                                self.jump.mask = true;
                                self.jump.focus = true;
                                self.jump.query.clear();
                            } else if !rows.is_empty() {
                                let rank = |r: &Target| {
                                    if mask || r.name == query {
                                        0
                                    } else if self.jump.mode == Destination::String
                                        && r.name.contains(query)
                                    {
                                        1
                                    } else if r.name.eq_ignore_ascii_case(query) {
                                        2
                                    } else if self.jump.mode == Destination::String
                                        || self.jump.mode == Destination::Error
                                    {
                                        3
                                    } else {
                                        4
                                    }
                                };
                                let best = rows.iter().map(&rank).min().unwrap();
                                let mut choices = rows.iter().filter(|r| rank(r) == best);
                                if best == 4 {
                                    self.jump.error =
                                        "No exact match. Choose a row or enter the full name."
                                            .into()
                                } else if let (Some(r), None) = (choices.next(), choices.next()) {
                                    destination = Some(r.clone())
                                } else {
                                    self.jump.error =
                                        "Ambiguous target. Select a row or refine the search."
                                            .into()
                                }
                            }
                        }
                    }
                    if !self.jump.error.is_empty() {
                        ui.colored_label(Color32::LIGHT_RED, &self.jump.error);
                    }
                    if ui.button("Cancel").clicked() {
                        ui.close()
                    }
                });
        });
        if let Some(t) = destination {
            match self.jump_target(t) {
                Ok(()) => self.jump.open = false,
                Err(e) => self.jump.error = e.into(),
            }
        } else if dialog.should_close() {
            self.jump.open = false
        }
    }
}

#[derive(Clone, Default)]
struct Target {
    name: String,
    parts: Vec<(Id, Option<Id>)>,
    point: Option<Point>,
    net: Option<Id>,
}
impl Target {
    fn point(name: String, p: Point) -> Self {
        Self {
            name,
            point: Some(p),
            ..Default::default()
        }
    }
    fn object(name: String, id: Id) -> Self {
        Self {
            name,
            parts: vec![(id, None)],
            ..Default::default()
        }
    }
}
fn destinations(pcb: bool) -> impl Iterator<Item = (Destination, &'static str)> {
    use Destination::*;
    [
        (Component, "Component"),
        (Pad, "Pad"),
        (Location, "New Location"),
        (Net, "Net"),
        (String, "String"),
        (Error, "Error Marker"),
    ]
    .into_iter()
    .filter(move |(d, _)| pcb || matches!(d, Component | Location))
}
fn point_label(p: Point) -> String {
    format!(
        "{} × {} mm",
        selection::width_mm(p.x),
        selection::width_mm(p.y)
    )
}
fn string_targets(s: &ProjectState) -> Vec<Target> {
    let mut out = vec![];
    for p in &s.pcb.board.primitives {
        if p.kind == eda_model::primitive::Kind::Text
            && !p.hidden_text()
            && let Some(&at) = p.points.first()
        {
            out.push(Target::point(p.lettering().into(), at))
        }
    }
    for c in &s.pcb.components {
        let style = eda_engine::legend::editable_style(c);
        if style.visible {
            let o = eda_engine::geometry::rotate(style.offset, c.rotation, c.bottom);
            out.push(Target::point(
                c.designator.clone(),
                Point::new(c.position.x + o.x, c.position.y + o.y),
            ))
        }
    }
    out
}
fn nearest(s: &ProjectState, net: Id, origin: Point) -> Option<Point> {
    use eda_engine::geometry::{self, P, Shape};
    let mut nearest = None;
    let mut offer = |id: Id, p: Point| {
        let dx = p.x as i128 - origin.x as i128;
        let dy = p.y as i128 - origin.y as i128;
        let key = (dx * dx + dy * dy, id, p.x, p.y);
        if nearest.as_ref().is_none_or(|(best, _)| key < *best) {
            nearest = Some((key, p));
        }
    };
    let project = |a: P, b: P| {
        let q = geometry::closest(origin.into(), a, b);
        Point::new(q.x.round() as i64, q.y.round() as i64)
    };
    for c in geometry::copper(s)
        .into_iter()
        .filter(|c| c.net_id == Some(net))
    {
        offer(
            c.object_id,
            if let Shape::Capsule(a, b, _) = c.shape {
                project(a, b)
            } else {
                c.shape.center()
            },
        );
    }
    // Fixed copper and generated pour islands are not primitives in copper().
    // Project to real contours, including the closing edge and void boundaries.
    let mut area = |id, inside, path: &[P]| {
        if inside {
            offer(id, origin)
        } else {
            for (&a, &b) in path.iter().zip(path.iter().cycle().skip(1)) {
                offer(id, project(a, b));
            }
        }
    };
    for f in s
        .pcb
        .board
        .fixed_copper
        .iter()
        .filter(|f| f.net_id == Some(net))
    {
        let path = f.vertices.iter().copied().map(P::from).collect::<Vec<_>>();
        area(f.id, geometry::inside_polygon(origin.into(), &path), &path);
    }
    for island in eda_engine::pours::fill(s).iter().filter(|v| v.net == net) {
        let inside = island.contains(origin);
        for contour in &island.contours {
            let path = contour.iter().map(|&[x, y]| P { x, y }).collect::<Vec<_>>();
            area(island.polygon, inside, &path);
        }
    }
    nearest.map(|(_, p)| p)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jump_to_net_keeps_the_nearest_pad_and_rejects_absent_nets() {
        let s = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_hierarchical/power_io.edaproj"),
        )
        .unwrap();
        let n = s
            .pcb
            .nets
            .iter()
            .find(|n| !n.member_pad_ids.is_empty())
            .unwrap();
        let id = n.member_pad_ids[0];
        let origin = object_position(&s, Tab::Pcb, id).unwrap();
        assert_eq!(nearest(&s, n.id, origin), Some(origin));
        assert_eq!(nearest(&s, Id::nil(), origin), None);
    }
    #[test]
    fn net_on_a_fixed_region_or_pour_without_a_pad() {
        use eda_model::{
            Layer, Net,
            pcb::{CopperKind, FixedCopper, Polygon, Zone},
        };
        let mut s = eda_engine::fixture::empty_project("Areas");
        let net = Id::new_v4();
        s.pcb.nets.push(Net {
            color: None,
            preserve_loops: false,
            member_pad_ids: vec![],
            id: net,
            name: "RETURN".into(),
        });
        let at = |x: i64, y: i64| Point::new(x * 400000, y * 400000);
        let rect =
            |x: i64, y: i64, w: i64, h: i64| FixedCopper::rectangle(at(x, y), at(x + w, y + h));
        s.pcb.board.outline = rect(0, 0, 40, 40);
        s.pcb.board.fixed_copper.push(FixedCopper {
            id: Id::new_v4(),
            net_id: Some(net),
            layer: Layer::TopCopper,
            kind: CopperKind::Fill,
            vertices: rect(4, 5, 6, 5),
            locked: false,
        });
        assert_eq!(nearest(&s, net, at(1, 7)), Some(at(4, 7)));
        assert_eq!(nearest(&s, net, at(5, 6)), Some(at(5, 6)));
        let mut polygon = Polygon::new(Layer::BottomCopper, Zone::Pour(net), rect(14, 14, 20, 20));
        polygon.remove_dead = false;
        polygon.voids.push(rect(18, 18, 6, 6));
        s.pcb.board.pours.polygons.push(polygon);
        assert_eq!(nearest(&s, net, at(28, 28)), Some(at(28, 28)));
        assert_eq!(nearest(&s, net, at(19, 21)), Some(at(18, 21)));
        s.pcb.board.pours.polygons[0].shelved = true;
        assert_eq!(nearest(&s, net, at(28, 28)), Some(at(10, 10)));
    }
    #[test]
    fn shift_pick_order_survives_toggle_and_tab_switch() {
        let mut selection = Selection::default();
        let [a, b, c] = [1, 2, 3].map(Id::from_u128);
        selection.canvas_pick(Some(c), false);
        selection.canvas_pick(Some(a), true);
        selection.canvas_pick(Some(b), true);
        assert_eq!(selection.in_pick_order(), [c, a, b]);
        selection.canvas_pick(Some(a), true);
        selection.canvas_pick(Some(a), true);
        let mut restored = Selection::default();
        restored.restore_ids(selection.in_pick_order());
        assert_eq!(restored.in_pick_order(), [c, b, a]);
        assert_eq!(restored.ids, [a, b, c]);
    }
    #[test]
    fn masks_and_delta_coordinates() {
        assert!(matches_mask("U15", "u?5"));
        assert!(matches_mask("IC1_CP", "i*?p"));
        assert!(!matches_mask("U15", "u?"));
        let mut jump = Jump {
            mils: true,
            coords: ["100", "-10", "-5", ""].map(String::from),
            ..Default::default()
        };
        assert_eq!(jump.point(), Some(Point::new(950000, -100000)));
        jump.coords[2] = "NaN".into();
        assert_eq!(jump.point(), None);
    }
}
