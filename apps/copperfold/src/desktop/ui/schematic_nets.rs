use super::*;
use eda_engine::connectivity::{CompiledNet, compile};

#[derive(Default)]
pub(super) struct NetNavigator {
    revision: Option<ProjectRevision>,
    nets: Vec<CompiledNet>,
    selected: Option<Id>,
}
impl NetNavigator {
    fn update(
        &mut self,
        state: &ProjectState,
        full: Option<&eda_model::Schematic>,
        revision: Option<ProjectRevision>,
    ) {
        if self.revision != revision {
            self.nets = if let Some(full) = full {
                let mut project = state.clone();
                project.schematic = full.clone();
                compile(&project)
            } else {
                compile(state)
            };
            self.nets
                .sort_by_cached_key(|net| net.names.first().cloned());
            self.revision = revision;
        }
    }
}
impl DesktopApp {
    pub(super) fn navigate_wire(&mut self, state: &ProjectState, id: Id) {
        self.sch_nets
            .update(state, self.documents.full_schematic.as_ref(), self.revision);
        if let Some(net) = self
            .sch_nets
            .nets
            .iter()
            .find(|n| n.drawing_ids.contains(&id))
        {
            self.sch_nets.selected = Some(id);
            self.selection.replace(None);
            self.selection.ids = net.drawing_ids.clone();
            if let Some(active) = &self.state {
                selection::retain_present(&mut self.selection.ids, active, self.tab);
            }
            self.refresh_selection();
            self.reveal(PanelTab::Navigator);
        }
    }
    pub(super) fn schematic_nets_panel(&mut self, ui: &mut egui::Ui) {
        let Some(state) = &self.state else {
            return;
        };
        self.sch_nets
            .update(state, self.documents.full_schematic.as_ref(), self.revision);
        ui.strong("Nets");
        for net in &self.sch_nets.nets {
            let Some(&id) = net.drawing_ids.first() else {
                continue;
            };
            let name = net
                .names
                .first()
                .cloned()
                .unwrap_or_else(|| format!("Unnamed · {} pins", net.pins.len()));
            let selected = self
                .sch_nets
                .selected
                .is_some_and(|old| net.drawing_ids.contains(&old));
            if ui.selectable_label(selected, name).clicked() {
                self.sch_nets.selected = Some(id);
                self.selection.replace(None);
                self.selection.ids = net.drawing_ids.clone();
                if let Some(active) = &self.state {
                    selection::retain_present(&mut self.selection.ids, active, self.tab);
                }
            }
        }
        if let Some(net) = self.sch_nets.nets.iter().find(|n| {
            self.sch_nets
                .selected
                .is_some_and(|id| n.drawing_ids.contains(&id))
        }) {
            ui.strong(format!("Pins on net ({})", net.pins.len()));
            let mut rows: Vec<_> = net
                .pins
                .iter()
                .filter_map(|pin| {
                    eda_engine::channels::locate(
                        self.documents
                            .full_schematic
                            .as_ref()
                            .unwrap_or(&state.schematic),
                        pin.component_id,
                    )
                    .map(|(part, instance, name)| {
                        (
                            format!("{}-{}", name, pin.number),
                            part.id,
                            instance,
                            pin.position,
                        )
                    })
                })
                .collect();
            rows.sort_by(|a, b| a.0.cmp(&b.0));
            let mut jump = None;
            for (name, id, instance, at) in rows {
                if ui.link(name).clicked() {
                    jump = Some((id, instance, at));
                }
            }
            if let Some((id, instance, at)) = jump {
                let tab = self.tab_for_object(id);
                self.select_tab(tab);
                self.documents.hierarchy.compiled = instance;
                self.selection.replace(Some(id));
                self.focused = Some((tab, at));
                self.jump_marker = self.focused;
            }
        }
    }
}

impl DesktopApp {
    pub(super) fn net_tooltip(&mut self, ui: &mut egui::Ui, state: &ProjectState, id: Id) {
        self.sch_nets
            .update(state, self.documents.full_schematic.as_ref(), self.revision);
        if let Some(net) = self
            .sch_nets
            .nets
            .iter()
            .find(|n| n.drawing_ids.contains(&id))
        {
            ui.strong(if net.names.is_empty() {
                "Unnamed".into()
            } else {
                net.names.join(" / ")
            });
            ui.label(format!(
                "Logical net · {} pins · {} objects",
                net.pins.len(),
                net.drawing_ids.len()
            ));
            ui.label(format!(
                "Physical connection · {} objects",
                eda_engine::connectivity::connected_drawing(state, id).len()
            ));
            ui.weak("Alt+click to highlight in Navigator");
        }
    }
}
