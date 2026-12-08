use super::*;

fn counterparts(state: &ProjectState, from: Tab, ids: &[Id]) -> Vec<Id> {
    let picked: HashSet<_> = ids.iter().copied().collect();
    let mut matched: Vec<_> = if from.is_schematic() {
        let physical: HashSet<_> = state
            .schematic
            .components
            .iter()
            .filter(|c| picked.contains(&c.id))
            .map(|c| c.physical_id())
            .collect();
        state
            .pcb
            .components
            .iter()
            .filter(|b| physical.contains(&b.source_component_id))
            .map(|b| b.id)
            .collect()
    } else if from == Tab::Pcb {
        let physical: HashSet<_> = state
            .pcb
            .components
            .iter()
            .filter(|p| picked.contains(&p.id))
            .map(|b| b.source_component_id)
            .collect();
        state
            .schematic
            .components
            .iter()
            .filter(|c| physical.contains(&c.physical_id()))
            .map(|c| c.id)
            .collect()
    } else {
        vec![]
    };
    matched.sort_unstable();
    matched.dedup();
    if from == Tab::Pcb {
        selection::retain_present(&mut matched, state, Tab::Schematic);
    }
    matched
}

impl DesktopApp {
    pub(super) fn matching_components(&self) -> Vec<Id> {
        self.state
            .as_ref()
            .map_or_else(Vec::new, |s| counterparts(s, self.tab, &self.selection.ids))
    }
    pub(super) fn jump_to_counterparts(&mut self) {
        let ids = self.matching_components();
        if ids.is_empty() {
            self.status = "No transferred component in the selection".into();
            return;
        }
        let target = if self.tab == Tab::Pcb {
            self.tab_for_object(ids[0])
        } else {
            Tab::Pcb
        };
        self.select_tab(target);
        self.selection.ids = ids;
        if let Some(state) = &self.state
            && let Some(p) = object_position(state, target, self.selection.ids[0])
        {
            self.focused = Some((target, p));
        }
        self.status = format!(
            "{} corresponding component(s) selected",
            self.selection.ids.len()
        );
    }
}

impl DesktopApp {
    fn show_probe_target(&mut self, tab: Tab, id: Id, point: Point, label: String) {
        let tab = if tab == Tab::Schematic {
            self.tab_for_object(id)
        } else {
            tab
        };
        if tab.is_schematic() {
            self.documents.hierarchy.last_sheet = Some(tab);
        }
        if self.split_visible() {
            self.panes.probe = Some((tab, id, point));
            self.documents.selections.insert(tab, vec![id]);
        } else {
            self.select_tab(tab);
            self.selection.replace(Some(id));
        }
        self.focused = Some((tab, point));
        self.jump_marker = self.focused;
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
        let placed = state.pcb.components.iter().find(|p| {
            p.source_component_id == component.physical_id()
                && Some(p.footprint_id) == component.footprint_id
        });
        ui.collapsing("Cross Probe Pins", |ui| {
            for pin in &symbol.pins {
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
                    let label = format!("{}-{} · {}", component.designator, number, pin.name);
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
        let owners: Vec<_> = full
            .components
            .iter()
            .filter(|c| {
                c.physical_id() == board.source_component_id
                    && c.footprint_id == Some(board.footprint_id)
            })
            .cloned()
            .collect();
        for component in owners {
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
                    pin.number == pad.number
                };
                if matches
                    && ui
                        .button(format!(
                            "Cross Probe Pin {}-{}",
                            symbol.part_designator(&component.designator),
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
                        format!("schematic pin {}-{}", component.designator, pin.number),
                    );
                }
            }
        }
    }
}

impl DesktopApp {
    pub(super) fn probe_at(&mut self, s: &ProjectState, view: &View, pos: Pos2) {
        let pcb_ids = if self.tab == Tab::Pcb {
            self.pick_candidates(s, view, pos)
        } else {
            Vec::new()
        };
        let mut closest = None;
        for c in &s.schematic.components {
            let Some(symbol) = s.symbols.symbols.iter().find(|sym| sym.id == c.symbol_id) else {
                continue;
            };
            let Some(part) = s.pcb.components.iter().find(|p| {
                p.source_component_id == c.physical_id() && Some(p.footprint_id) == c.footprint_id
            }) else {
                continue;
            };
            for pin in &symbol.pins {
                if pin.hidden && self.tab.is_schematic() {
                    continue;
                }
                let point = symbol_world(c.position, pin.position, (c.rotation, c.mirrored));
                let is_sheet = self.tab.is_schematic();
                let dist = view.screen(point).distance_sq(pos);
                if is_sheet && dist > 100. {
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
                        .is_none_or(|(best, _, _, _, _)| hit < *best)
                    {
                        let (tab, id, at) = if is_sheet {
                            (Tab::Pcb, pad.id, pad_point)
                        } else {
                            (Tab::Schematic, c.id, point)
                        };
                        closest = Some((
                            hit,
                            tab,
                            id,
                            at,
                            format!("{}-{} · {}", c.designator, pin.number, pin.name),
                        ));
                    }
                }
            }
        }
        if let Some((_, tab, id, at, label)) = closest {
            self.show_probe_target(tab, id, at, label);
        } else {
            self.status = "Cross Probe · choose a mapped schematic pin or PCB pad".into();
        }
    }
}
