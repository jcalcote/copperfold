use super::*;
use crate::desktop::surface;

#[derive(Clone, Copy, PartialEq, Default)]
enum Destination {
    #[default]
    Component,
    Pad,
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
    messages: Vec<Id>,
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
    pub(super) fn jump_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Jump", |ui| {
            for (mode, label) in [
                (
                    Destination::Component,
                    if self.tab == Tab::Pcb {
                        "Component"
                    } else {
                        "Jump Component"
                    },
                ),
                (Destination::Pad, "Pad"),
                (Destination::Location, "New Location"),
            ] {
                if (mode != Destination::Pad || self.tab == Tab::Pcb) && ui.button(label).clicked()
                {
                    self.open_jump();
                    self.jump.mode = mode;
                    ui.close();
                }
            }
        });
    }
    pub(super) fn open_jump(&mut self) {
        self.jump = Jump {
            open: true,
            focus: true,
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
    fn jump_rows(&self) -> Vec<(String, Vec<Id>)> {
        let Some(state) = self.state.as_ref() else {
            return vec![];
        };
        if self.jump.mode == Destination::Pad {
            return state
                .pcb
                .pads
                .iter()
                .filter_map(|pad| {
                    let c = state
                        .pcb
                        .components
                        .iter()
                        .find(|c| c.id == pad.component_id)?;
                    Some((format!("{}-{}", c.designator, pad.number), vec![pad.id]))
                })
                .collect();
        }
        if self.tab == Tab::Pcb {
            return state
                .pcb
                .components
                .iter()
                .map(|c| (c.designator.clone(), vec![c.id]))
                .collect();
        }
        let sch = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&state.schematic);
        let mut packages = std::collections::BTreeMap::new();
        for part in &sch.components {
            let order = state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == part.symbol_id)
                .and_then(|s| s.unit)
                .map_or(0, |u| u.number);
            packages
                .entry((part.designator.clone(), part.package_id.unwrap_or(part.id)))
                .or_insert_with(Vec::new)
                .push((order, part.id));
        }
        let mut rows = Vec::new();
        for c in &sch.components {
            if let Some(sym) = state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == c.symbol_id && s.unit.is_some())
            {
                for numeric in [false, true] {
                    rows.push((sym.shown_designator(&c.designator, numeric), vec![c.id]));
                }
            }
        }
        packages
            .into_iter()
            .map(|((name, _), mut parts)| {
                parts.sort();
                (name, parts.into_iter().map(|(_, id)| id).collect())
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
        if !busy {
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
                for &id in &self.jump.messages {
                    let Some(c) = sch.components.iter().find(|c| c.id == id) else {
                        continue;
                    };
                    let name = state
                        .symbols
                        .symbols
                        .iter()
                        .find(|s| s.id == c.symbol_id)
                        .map_or_else(
                            || c.designator.clone(),
                            |s| {
                                s.shown_designator(
                                    &c.designator,
                                    self.preferences.numeric_unit_suffix,
                                )
                            },
                        );
                    if ui
                        .selectable_label(
                            self.selection.contains(id),
                            format!(
                                "Jump · {name} · {}",
                                self.document_name(self.tab_for_object(id))
                            ),
                        )
                        .double_clicked()
                    {
                        target = Some(id);
                    }
                }
            });
        if let Some(id) = target
            && let Err(msg) = self.jump_to(Some(id), None, true)
        {
            self.status = msg.into();
        }
    }
    pub(super) fn jump_dialog(&mut self, ctx: &egui::Context) {
        if !self.jump.open {
            return;
        }
        let pcb = self.tab == Tab::Pcb;
        let mut destination = None;
        let dialog = surface::dialog(ctx, "jump_destination").show(ctx, |ui| {
            surface::title(
                ui,
                if self.jump.mask {
                    "Components Placed"
                } else {
                    "Jump"
                },
                surface::Size::Form,
            );
            ui.horizontal(|ui| {
                for (mode, title) in [
                    (Destination::Component, "Component"),
                    (Destination::Pad, "Pad"),
                    (Destination::Location, "New Location"),
                ] {
                    if (mode != Destination::Pad || pcb)
                        && ui
                            .selectable_value(&mut self.jump.mode, mode, title)
                            .clicked()
                    {
                        self.jump.focus = true;
                        self.jump.query.clear();
                        self.jump.mask = false;
                        self.jump.error.clear();
                    }
                }
            });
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
                    if self.jump.focus {
                        edit.request_focus();
                        self.jump.focus = false;
                    }
                    if edit.changed() {
                        self.jump.error.clear();
                    }
                }
                if ui.button("Jump to Location").clicked() || enter {
                    if let Some(p) = self.jump.point() {
                        destination = Some((vec![], Some(p)));
                    } else {
                        self.jump.error = "Enter valid X, Y and optional offsets".into();
                    }
                }
            } else {
                ui.label(if self.jump.mask {
                    "Mask"
                } else if self.jump.mode == Destination::Pad {
                    "Component-Pad"
                } else {
                    "Component designator"
                });
                let edit = ui.text_edit_singleline(&mut self.jump.query);
                if self.jump.focus {
                    edit.request_focus();
                    self.jump.focus = false;
                }
                if edit.changed() {
                    self.jump.error.clear();
                }
                let query = self.jump.query.trim().to_lowercase();
                let mut rows = self.jump_rows();
                rows.retain(|(name, _)| {
                    if self.jump.mask && !query.is_empty() {
                        matches_mask(name, &query)
                    } else {
                        query == "?" || name.to_lowercase().contains(&query)
                    }
                });
                rows.sort();
                if rows.is_empty() {
                    ui.label("No matching object");
                }
                egui::ScrollArea::vertical()
                    .max_height(180.)
                    .show(ui, |ui| {
                        for (name, ids) in &rows {
                            let label = if pcb {
                                name.clone()
                            } else {
                                format!(
                                    "{name} · {}",
                                    self.document_name(self.tab_for_object(ids[0]))
                                )
                            };
                            if ui.selectable_label(false, label).clicked() {
                                destination = Some((ids.clone(), None));
                            }
                        }
                    });
                if ui.button("OK").clicked() || enter {
                    if pcb
                        && self.jump.mode == Destination::Component
                        && query == "?"
                        && !self.jump.mask
                    {
                        self.jump.mask = true;
                        self.jump.focus = true;
                        self.jump.query.clear();
                    } else {
                        let mut choices = rows.iter().filter(|(name, _)| {
                            rows.len() == 1 || name.eq_ignore_ascii_case(&query)
                        });
                        if let (Some((_, ids)), None) = (choices.next(), choices.next()) {
                            destination = Some((ids.clone(), None));
                        } else if !rows.is_empty() {
                            self.jump.error =
                                "Ambiguous target. Select a row or refine the search.".into();
                        }
                    }
                }
            }
            if !self.jump.error.is_empty() {
                ui.colored_label(Color32::LIGHT_RED, &self.jump.error);
            }
            if ui.button("Cancel").clicked() {
                ui.close();
            }
        });
        if let Some((ids, point)) = destination {
            match self.jump_to(ids.first().copied(), point, !pcb) {
                Ok(()) => {
                    if !pcb && !ids.is_empty() {
                        self.jump.messages = ids;
                        self.reveal(PanelTab::Messages);
                    }
                    self.jump.open = false;
                }
                Err(msg) => self.jump.error = msg.into(),
            }
        } else if dialog.should_close() {
            self.jump.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
