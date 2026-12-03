use super::*;

impl DesktopApp {
    pub(super) fn board_nets_panel(&mut self, ui: &mut egui::Ui) {
        let Some(state) = &self.state else {
            return;
        };
        ui.strong("Nets");
        ui.add(egui::TextEdit::singleline(&mut self.board_net_search).hint_text("Filter nets"));
        if ui
            .selectable_label(self.highlight_net.is_none(), "All nets")
            .clicked()
        {
            self.highlight_net = None;
        }
        let query = self.board_net_search.trim().to_lowercase();
        for net in &state.pcb.nets {
            if net.name.to_lowercase().contains(&query)
                && ui
                    .selectable_label(self.highlight_net == Some(net.id), &net.name)
                    .clicked()
            {
                self.highlight_net = Some(net.id);
            }
        }
        if let Some(net) = state
            .pcb
            .nets
            .iter()
            .find(|n| Some(n.id) == self.highlight_net)
        {
            ui.separator();
            ui.strong(&net.name);
            let mut hidden = self.hidden_connections.contains(&net.id);
            if ui.checkbox(&mut hidden, "Hide Connections").changed() {
                if hidden {
                    self.hidden_connections.insert(net.id);
                } else {
                    self.hidden_connections.remove(&net.id);
                    self.view_connections = true;
                }
            }
            let tracks: Vec<_> = state
                .pcb
                .tracks
                .iter()
                .filter(|t| t.net_id == net.id)
                .collect();
            let vias: Vec<_> = state
                .pcb
                .vias
                .iter()
                .filter(|v| v.net_id == net.id)
                .collect();
            let length = tracks.iter().fold(0.0, |total, track| {
                total + eda_engine::board_report::track_length_mm(track)
            });
            ui.label(format!(
                "{} pads · {} tracks · {} vias",
                net.member_pad_ids.len(),
                tracks.len(),
                vias.len()
            ));
            ui.label(format!("Planar track length {length:.3} mm"));
            if ui
                .add_enabled(!tracks.is_empty(), egui::Button::new("Select Tracks"))
                .clicked()
            {
                self.selection.replace(None);
                self.selection.ids = tracks.iter().map(|t| t.id).collect();
                self.selection.ids.sort_unstable();
                self.reveal(PanelTab::Properties);
                return;
            }
            if !vias.is_empty() {
                ui.collapsing("Vias on net", |ui| {
                    for via in &vias {
                        if ui
                            .link(format!(
                                "({}, {}) mm",
                                selection::width_mm(via.position.x),
                                selection::width_mm(via.position.y)
                            ))
                            .clicked()
                        {
                            self.selection.replace(Some(via.id));
                            self.focused = Some((Tab::Pcb, via.position));
                            self.jump_marker = self.focused;
                        }
                    }
                });
            }
            ui.strong("Nodes on net");
            let mut nodes: Vec<_> = state
                .pcb
                .pads
                .iter()
                .filter(|p| p.net_id == Some(net.id))
                .filter_map(|p| {
                    state
                        .pcb
                        .components
                        .iter()
                        .find(|c| c.id == p.component_id)
                        .map(|c| (format!("{}-{}", c.designator, p.number), p.id))
                })
                .collect();
            nodes.sort();
            for (name, id) in nodes {
                if ui
                    .selectable_label(self.selection.contains(id), name)
                    .clicked()
                    && let Some(p) = object_position(state, Tab::Pcb, id)
                {
                    self.selection.replace(Some(id));
                    self.focused = Some((Tab::Pcb, p));
                    self.jump_marker = Some((Tab::Pcb, p));
                }
            }
        }
    }
}
