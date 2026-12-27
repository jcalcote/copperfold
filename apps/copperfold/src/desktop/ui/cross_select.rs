use super::*;

mod links;
mod sync;
pub(super) use sync::State;
pub(super) use sync::pin_info;
impl DesktopApp {
    pub(super) fn toggle_cross_select(&mut self) {
        let mut prefs = self.preferences.clone();
        prefs.cross_select = !prefs.cross_select;
        if let Err(e) = prefs.save_checked(&self.preferences) {
            self.status = format!("Cannot save Cross Select Mode · {e}");
            return;
        }
        self.status = format!(
            "Cross Select Mode {}",
            if prefs.cross_select { "on" } else { "off" }
        );
        self.preferences = prefs;
        if !self.preferences.cross_select {
            self.documents.cross.clear();
        }
    }
    pub(super) fn jump_to_counterparts(&mut self) {
        self.transfer(true, None);
    }
}

impl DesktopApp {
    pub(super) fn show_probe_target(&mut self, tab: Tab, id: Id, point: Point, label: String) {
        let tab = if tab == Tab::Schematic {
            self.tab_for_object(id)
        } else {
            tab
        };
        self.panes.probe = None;
        self.jump_marker = None;
        self.focused = None;
        if self.document_id(tab).is_none() {
            self.status = "Cross Probe · corresponding project document missing".into();
            return;
        }
        if self.state.is_some() && !self.cross_allowed(tab, &self.full_state()).contains(&id) {
            self.status = "Cross Probe · target hidden, filtered or locked".into();
            return;
        }
        if self.tool == Tool::Probe {
            if !self.documents.tabs.contains(&tab) {
                self.status = format!(
                    "Cross Probe · open {} to see {label}",
                    self.document_name(tab)
                );
                return;
            }
            self.panes.probe = Some((tab, id, point));
            if self.panes.live.contains(&tab) {
                self.focused = Some((tab, point));
            } else {
                self.status =
                    format!("Cross Probe · {label} · split editors or Ctrl+click to jump");
                return;
            }
        } else {
            self.select_tab(tab);
            if self.tab != tab {
                return;
            }
            self.selection.replace(Some(id));
            self.focused = Some((tab, point));
            self.jump_marker = self.focused;
        }
        self.status = format!("Cross Probe · {label}");
    }

    pub(super) fn probe_component_pins(
        &mut self,
        ui: &mut egui::Ui,
        state: &ProjectState,
        component: &eda_model::Component,
    ) {
        let Some(symbol) = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == component.symbol_id)
        else {
            return;
        };
        let full = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&state.schematic);
        let mut links = eda_engine::channels::physical_occurrences(full)
            .filter(|(part, _, tab, _)| {
                part.part_options.on_board()
                    && part.id == component.id
                    && self
                        .documents
                        .hierarchy
                        .compiled
                        .is_none_or(|id| Some(id) == *tab)
            })
            .filter_map(|(_, physical, _, _)| {
                state.pcb.components.iter().find(|b| {
                    b.source_component_id == physical
                        && Some(b.footprint_id) == component.footprint_id
                })
            });
        let placed = links.next();
        if links.next().is_some() {
            ui.label("Cross Probe · ambiguous channel, probe from a PCB pad");
            return;
        }
        drop(links);
        ui.collapsing("Cross Probe Pins", |ui| {
            for pin in &symbol.pins {
                if state
                    .schematic
                    .bindings
                    .iter()
                    .any(|b| b.component_id == component.id)
                    && !state
                        .schematic
                        .bindings
                        .iter()
                        .any(|b| b.component_id == component.id && b.symbol_pin_id == pin.id)
                {
                    ui.label(format!("Pin {} · no applied mapping", pin.number));
                    continue;
                }
                let mapped = eda_engine::eco::mapped_footprint_pads(
                    state,
                    component.id,
                    pin.id,
                    &pin.number,
                );
                for number in pin.pad_numbers() {
                    let pad = placed.and_then(|part| {
                        state.pcb.pads.iter().find(|p| {
                            p.component_id == part.id
                                && mapped.contains(&p.footprint_pad_id)
                                && (mapped.len() == 1 || p.number == *number)
                        })
                    });
                    let label = format!(
                        "{}-{} · {}",
                        component.designator,
                        number,
                        symbol
                            .active_function(pin, &component.part_options)
                            .map_or(&pin.name, |f| &f.name)
                    );
                    if ui
                        .add_enabled(pad.is_some(), egui::Button::new(&label))
                        .clicked()
                        && let Some(pad) = pad
                        && let Some(at) = object_position(state, Tab::Pcb, pad.id)
                    {
                        self.show_probe_target(
                            Tab::Pcb,
                            pad.id,
                            at,
                            format!("PCB pad {}-{}", component.designator, pad.number),
                        );
                    }
                }
            }
        });
    }
    pub(super) fn probe_pad_pins(
        &mut self,
        ui: &mut egui::Ui,
        state: &ProjectState,
        pad: &eda_model::PcbPad,
    ) {
        let Some(board) = state
            .pcb
            .components
            .iter()
            .find(|p| p.id == pad.component_id)
        else {
            return;
        };
        // Clone the sheet graph so a jump can switch the active document.
        let full = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&state.schematic);
        let owners: Vec<_> = eda_engine::channels::physical_occurrences(full)
            .filter(|(c, id, _, _)| {
                c.part_options.on_board()
                    && *id == board.source_component_id
                    && c.footprint_id == Some(board.footprint_id)
            })
            .map(|(c, _, tab, name)| (c.clone(), tab, name))
            .collect();
        for (component, channel, name) in owners {
            let Some(symbol) = state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == component.symbol_id)
            else {
                return;
            };
            for pin in &symbol.pins {
                let full = self
                    .documents
                    .full_schematic
                    .as_ref()
                    .unwrap_or(&state.schematic);
                let mut bindings = full
                    .bindings
                    .iter()
                    .filter(|b| b.component_id == component.id && b.symbol_pin_id == pin.id)
                    .peekable();
                let matches = if bindings.peek().is_some() {
                    bindings.any(|b| b.footprint_pad_id == pad.footprint_pad_id)
                } else {
                    !full.bindings.iter().any(|b| b.component_id == component.id)
                        && pin.number == pad.number
                };
                if matches
                    && ui
                        .button(format!(
                            "Cross Probe Pin {}-{}",
                            symbol.part_designator(&name),
                            pin.number
                        ))
                        .clicked()
                {
                    let delta = eda_engine::geometry::rotate(
                        pin.position,
                        component.rotation,
                        component.mirrored,
                    );
                    let at = Point::new(
                        component.position.x + delta.x,
                        component.position.y + delta.y,
                    );
                    self.show_probe_target(
                        Tab::Schematic,
                        component.id,
                        at,
                        format!("schematic pin {}-{}", name, pin.number),
                    );
                    if self.tab.is_schematic() {
                        self.documents.hierarchy.compiled = channel;
                    }
                }
            }
        }
    }
}

impl DesktopApp {
    pub(super) fn probe_at(&mut self, s: &ProjectState, view: &View, pos: Pos2, jump: bool) {
        self.panes.probe = None;
        self.focused = None;
        self.jump_marker = None;
        let mut ambiguous = false;
        let pcb_ids = if self.tab == Tab::Pcb {
            self.pick_candidates(s, view, pos)
        } else {
            Vec::new()
        };
        let mut closest = None;
        let full = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&s.schematic);
        let sheet: HashSet<_> = s.schematic.components.iter().map(|c| c.id).collect();
        let mut projected;
        let s = if self.tab == Tab::Pcb {
            projected = s.clone();
            projected.schematic = full.clone();
            &projected
        } else {
            s
        };
        for (c, physical, channel, designator) in eda_engine::channels::physical_occurrences(full) {
            if !c.part_options.on_board()
                || self.tab.is_schematic() && !sheet.contains(&c.id)
                || self
                    .documents
                    .hierarchy
                    .compiled
                    .is_some_and(|id| channel != Some(id))
            {
                continue;
            }
            let Some(symbol) = s.symbols.symbols.iter().find(|sym| sym.id == c.symbol_id) else {
                continue;
            };
            let mut targets = s.pcb.components.iter().filter(|p| {
                p.source_component_id == physical && Some(p.footprint_id) == c.footprint_id
            });
            let Some(part) = targets.next() else { continue };
            let duplicate = targets.next().is_some() || part.pending_gate_swap.is_some();
            for pin in &symbol.pins {
                if pin.hidden
                    || self.tab.is_schematic()
                        && (!self.sch_filter.components || !self.allows(c.id))
                {
                    continue;
                }
                let point = symbol_world(c.position, pin.position, (c.rotation, c.mirrored));
                let is_sheet = self.tab.is_schematic();
                let dist = view.screen(point).distance_sq(pos);
                if is_sheet && dist > 100. {
                    continue;
                }
                // A partial explicit map cannot be completed safely by guessing from numbers.
                if s.schematic.bindings.iter().any(|b| b.component_id == c.id)
                    && !s
                        .schematic
                        .bindings
                        .iter()
                        .any(|b| b.component_id == c.id && b.symbol_pin_id == pin.id)
                {
                    continue;
                }
                let lands = eda_engine::eco::mapped_footprint_pads(s, c.id, pin.id, &pin.number);
                for pad in
                    s.pcb.pads.iter().filter(|p| {
                        p.component_id == part.id && lands.contains(&p.footprint_pad_id)
                    })
                {
                    if !is_sheet && !pcb_ids.iter().any(|(id, _)| *id == pad.id) {
                        continue;
                    }
                    let Some(pad_point) = object_position(s, Tab::Pcb, pad.id) else {
                        continue;
                    };
                    let hit = if is_sheet {
                        dist
                    } else {
                        view.screen(pad_point).distance_sq(pos)
                    };
                    if closest
                        .as_ref()
                        .is_some_and(|(best, _, _, _, _, _)| hit == *best)
                    {
                        ambiguous = true;
                    }
                    if closest
                        .as_ref()
                        .is_none_or(|(best, _, _, _, _, _)| hit < *best)
                    {
                        ambiguous = duplicate;
                        let (tab, id, at) = if is_sheet {
                            (Tab::Pcb, pad.id, pad_point)
                        } else {
                            (Tab::Schematic, c.id, point)
                        };
                        closest = Some((
                            hit,
                            channel,
                            tab,
                            id,
                            at,
                            format!(
                                "{}-{} · {}",
                                designator,
                                pin.number,
                                symbol
                                    .active_function(pin, &c.part_options)
                                    .map_or(&pin.name, |f| &f.name)
                            ),
                        ));
                    }
                }
            }
        }
        if ambiguous {
            self.status = "Cross Probe · ambiguous pin or pad mapping".into();
            return;
        }
        if let Some((_, channel, tab, id, at, label)) = closest {
            if jump {
                self.tool = Tool::Select;
            }
            self.show_probe_target(tab, id, at, label);
            if tab == Tab::Schematic {
                if self.tab.is_schematic() {
                    self.documents.hierarchy.compiled = channel;
                } else if let Some((target, ..)) = self.panes.probe {
                    self.documents.cross.channels.remove(&target);
                    if let Some(ch) = channel {
                        self.documents.cross.channels.insert(target, ch);
                    }
                }
            }
        } else {
            self.status = "Cross Probe · choose a mapped schematic pin or PCB pad".into();
        }
    }
}

#[test]
fn selection_probe_is_independent_until_an_explicit_jump() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    let s = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    eda_format::project_io::save_all(&path, &s).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    app.preferences = Default::default();
    let c = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "J3")
        .unwrap();
    let symbol = s
        .symbols
        .symbols
        .iter()
        .find(|sym| sym.id == c.symbol_id)
        .unwrap();
    let pcb = s
        .pcb
        .components
        .iter()
        .find(|p| p.source_component_id == c.physical_id())
        .unwrap();
    let view = View {
        pcb_origin: None,
        rect: Rect::from_min_size(Pos2::ZERO, Vec2::splat(800.)),
        camera: Camera {
            scale: 25.,
            vertical: 1.,
            center: Vec2::ZERO,
        },
    };
    app.select_tab(Tab::Pcb);
    app.selection.replace(Some(pcb.id));
    app.select_tab(Tab::Schematic);
    app.selection.replace(Some(c.id));
    app.panes.live = vec![Tab::Pcb, Tab::Schematic];
    app.bar_tool(Tool::Probe);
    let revision = app.revision;
    for number in ["1", "3"] {
        let pin = symbol.pins.iter().find(|p| p.number == number).unwrap();
        let pad = s
            .pcb
            .pads
            .iter()
            .find(|p| p.component_id == pcb.id && p.number == number)
            .unwrap();
        let pos = view.screen(symbol_world(
            c.position,
            pin.position,
            (c.rotation, c.mirrored),
        ));
        app.probe_at(&s, &view, pos, false);
        assert_eq!(app.panes.probe.map(|v| v.1), Some(pad.id), "{}", app.status);
        assert_eq!(app.documents.selections[&Tab::Pcb], vec![pcb.id]);
        assert_eq!(app.selection.single(), Some(c.id));
        if number == "3" {
            app.probe_at(&s, &view, Pos2::new(-1e6, -1e6), false);
            assert!(app.panes.probe.is_none());
            let mut remapped = s.clone();
            let pad1 = s
                .pcb
                .pads
                .iter()
                .find(|p| p.component_id == pcb.id && p.number == "1")
                .unwrap();
            remapped
                .schematic
                .bindings
                .retain(|b| b.component_id != c.id);
            remapped
                .schematic
                .bindings
                .push(eda_model::schematic::PinBinding {
                    id: Id::nil(),
                    component_id: c.id,
                    symbol_pin_id: pin.id,
                    footprint_pad_id: pad1.footprint_pad_id,
                });
            app.probe_at(&remapped, &view, pos, false);
            assert_eq!(app.panes.probe.map(|v| v.1), Some(pad1.id));
            let pin1 = symbol.pins.iter().find(|p| p.number == "1").unwrap();
            let missing = view.screen(symbol_world(
                c.position,
                pin1.position,
                (c.rotation, c.mirrored),
            ));
            app.probe_at(&remapped, &view, missing, false);
            assert!(app.panes.probe.is_none());
            app.probe_at(&s, &view, pos, true);
            assert!(app.tab == Tab::Pcb);
            assert_eq!(app.selection.single(), Some(pad.id));
            app.bar_tool(Tool::Probe);
            let at = object_position(&s, Tab::Pcb, pad.id).unwrap();
            app.probe_at(&s, &view, view.screen(at), false);
            assert_eq!(app.panes.probe.map(|v| v.1), Some(c.id), "{}", app.status);
        }
    }
    assert_eq!(app.revision, revision);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Options {
    pub components: bool,
    pub pins: bool,
    pub nets: bool,
    pub dim: bool,
    pub zoom: bool,
    pub focus: bool,
    pub reposition: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            components: true,
            pins: true,
            nets: true,
            dim: false,
            zoom: true,
            focus: false,
            reposition: false,
        }
    }
}
impl Options {
    pub(super) fn controls(&mut self, ui: &mut egui::Ui, on: &mut bool) {
        ui.checkbox(on, "Cross Selection");
        ui.add_enabled_ui(*on, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.dim, "Dimming");
                ui.checkbox(&mut self.zoom, "Zooming");
            });
            ui.checkbox(&mut self.reposition, "Reposition selected component in PCB")
                .on_hover_text("Ctrl+Shift+Y by default. Placement uses components only.");
            ui.checkbox(
                &mut self.focus,
                "Focus document containing selection if visible",
            );
            ui.add_enabled_ui(!self.reposition, |ui| {
                let mut forced = Self {
                    pins: false,
                    nets: false,
                    ..Default::default()
                };
                let o = if self.reposition { &mut forced } else { self };
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut o.components, "Components");
                    ui.checkbox(&mut o.nets, "Nets");
                    ui.checkbox(&mut o.pins, "Pins");
                });
            });
        });
    }
}
impl DesktopApp {
    pub(super) fn toggle_reposition(&mut self) {
        if !self.preferences.cross_select {
            self.status = "Enable Cross Select Mode before automatic repositioning".into();
            return;
        }
        let mut prefs = self.preferences.clone();
        prefs.cross.reposition ^= true;
        if let Err(e) = prefs.save_checked(&self.preferences) {
            self.status = format!("Cannot save reposition setting · {e}");
            return;
        }
        self.status = format!(
            "Reposition selected component in PCB {}",
            if prefs.cross.reposition {
                "on · components only"
            } else {
                "off"
            }
        );
        self.preferences = prefs;
    }
}

#[cfg(test)]
mod tests;
