use super::*;

fn counterparts(state: &ProjectState, from: Tab, ids: &[Id]) -> Vec<Id> {
    let mut matched: Vec<_> = state
        .pcb
        .components
        .iter()
        .filter_map(|part| {
            let (source, target) = match from {
                Tab::Schematic => (part.source_component_id, part.id),
                Tab::Pcb => (part.id, part.source_component_id),
                Tab::OutputJob => return None,
            };
            ids.binary_search(&source).is_ok().then_some(target)
        })
        .collect();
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
            Tab::Schematic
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
        self.select_tab(tab);
        self.selection.replace(Some(id));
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
            p.source_component_id == component.id && Some(p.footprint_id) == component.footprint_id
        });
        ui.collapsing("Cross Probe Pins", |ui| {
            for pin in &symbol.pins {
                let mapped =
                    eda_engine::eco::mapped_footprint_pad(state, component.id, pin.id, &pin.number);
                let pad =
                    placed.and_then(|part| {
                        state.pcb.pads.iter().find(|p| {
                            p.component_id == part.id && Some(p.footprint_pad_id) == mapped
                        })
                    });
                let label = format!("{}-{} · {}", component.designator, pin.number, pin.name);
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
        let Some(component) = state.schematic.components.iter().find(|c| {
            c.id == board.source_component_id && c.footprint_id == Some(board.footprint_id)
        }) else {
            return;
        };
        let Some(symbol) = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == component.symbol_id)
        else {
            return;
        };
        for pin in &symbol.pins {
            if eda_engine::eco::mapped_footprint_pad(state, component.id, pin.id, &pin.number)
                == Some(pad.footprint_pad_id)
                && ui
                    .button(format!(
                        "Cross Probe Pin {}-{}",
                        component.designator, pin.number
                    ))
                    .clicked()
            {
                let delta = eda_engine::geometry::rotate(pin.position, component.rotation, false);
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
