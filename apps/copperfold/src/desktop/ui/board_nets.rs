use super::*;
use crate::desktop::surface;

fn preserve_control(ui: &mut egui::Ui, net: &eda_model::Net) -> Option<Command> {
    let mut enabled = net.preserve_loops;
    ui.checkbox(&mut enabled, "Preserve Loops")
        .on_hover_text("Keep intentional parallel routes on this net. Saved with the board.")
        .changed()
        .then_some(Command::SetPreserveLoops {
            net_id: net.id,
            enabled,
        })
}

impl DesktopApp {
    pub(super) fn edit_loop_dialog(&mut self, ctx: &egui::Context) {
        let Some((id, mut enabled, revision)) = self.edit_loops.take() else {
            return;
        };
        if self.revision != Some(revision) || self.tab != Tab::Pcb {
            self.status = "Board changed · inspect net settings again".into();
            return;
        }
        let Some(net) = self
            .state
            .as_ref()
            .and_then(|s| s.pcb.nets.iter().find(|n| n.id == id))
        else {
            return;
        };
        let mut apply = false;
        let mut cancel = false;
        let modal = surface::dialog(ctx, "edit net loops").show(ctx, |ui| {
            ui.heading(format!("Edit Net · {}", net.name));
            ui.checkbox(&mut enabled, "Preserve Loops");
            ui.horizontal(|ui| {
                apply = ui.button("OK").clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if apply {
            if net.preserve_loops != enabled {
                self.execute(Command::SetPreserveLoops {
                    net_id: id,
                    enabled,
                });
            }
        } else if !cancel && !modal.should_close() {
            self.edit_loops = Some((id, enabled, revision));
        }
    }

    pub(super) fn board_nets_panel(&mut self, ui: &mut egui::Ui) {
        if ui.button("From-To Editor").clicked() {
            self.reset_editor_interaction();
            self.from_to = Some(Default::default())
        }
        self.timing_button(ui);
        self.signal_button(ui, signal_tools::Page::Pairs, "Differential Pairs Editor…");
        if ui
            .button("Clear")
            .on_hover_text(self.command_tip(EditorAction::ClearFilter))
            .clicked()
        {
            self.command_click(ui, EditorAction::ClearFilter);
        }
        let Some(state) = &self.state else {
            return;
        };
        let class = &mut self.pcb_ui.net_class;
        let mut clicked = None;
        egui::ComboBox::from_label("Net Class")
            .selected_text(if class.is_empty() {
                "All"
            } else {
                class.as_str()
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(class, String::new(), "All");
                for c in &state.pcb.board.routing.classes {
                    ui.selectable_value(class, c.name.clone(), &c.name);
                }
            });
        ui.strong("Nets");
        ui.add(egui::TextEdit::singleline(&mut self.board_net_search).hint_text("Filter nets"));
        if ui
            .selectable_label(self.highlight_net.is_none(), "All nets")
            .clicked()
        {
            self.highlight_net = None;
            clicked = Some(None);
        }
        let query = state.manifest.signal_key(if state.manifest.exact_names() {
            &self.board_net_search
        } else {
            self.board_net_search.trim()
        });
        for net in &state.pcb.nets {
            if !class.is_empty()
                && !state
                    .pcb
                    .board
                    .routing
                    .classes
                    .iter()
                    .any(|c| c.name == *class && c.nets.contains(&net.id))
            {
                continue;
            }
            if !state.manifest.signal_key(&net.name).contains(&query) {
                continue;
            }
            let row = ui.selectable_label(
                if self.preferences.cross_select
                    && self.preferences.cross.nets
                    && !self.preferences.cross.reposition
                {
                    self.physical_ui.selected_nets.contains(&net.id)
                } else {
                    self.highlight_net == Some(net.id)
                },
                &net.name,
            );
            if row.clicked() {
                clicked = Some(Some(net.id));
                self.highlight_net = Some(net.id);
            }
            if row.double_clicked() {
                self.edit_loops = self
                    .revision
                    .map(|revision| (net.id, net.preserve_loops, revision));
            }
            let mut change = None;
            row.context_menu(|ui| {
                change = preserve_control(ui, net);
                if change.is_some() {
                    ui.close();
                }
            });
            if let Some(cmd) = change {
                self.execute(cmd);
                return;
            }
        }
        if let Some(id) = clicked
            && self.preferences.cross_select
        {
            self.cross_net_pick(
                true,
                id.into_iter().collect(),
                id.is_some() && ui.input(|i| i.modifiers.command || i.modifiers.shift),
            );
            return;
        }
        if let Some(net) = state
            .pcb
            .nets
            .iter()
            .find(|n| Some(n.id) == self.highlight_net)
        {
            ui.separator();
            ui.strong(&net.name);
            if let Some(cmd) = preserve_control(ui, net) {
                self.execute(cmd);
                return;
            }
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
            for (label, display) in [
                ("Zoom", query_panel::Display::Normal),
                ("Mask", query_panel::Display::Mask),
            ] {
                if ui.button(label).clicked() {
                    let ids =
                        eda_engine::queries::net_objects(&state.pcb, &HashSet::from([net.id]));
                    self.apply_results(
                        ids,
                        query_panel::Options {
                            zoom: true,
                            select: false,
                            clear: true,
                            display,
                            selected: false,
                        },
                        None,
                        None,
                    );
                    return;
                }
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
            ui.add(
                egui::TextEdit::singleline(&mut self.pcb_ui.terminal).hint_text("Filter terminals"),
            );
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
                if !name
                    .to_lowercase()
                    .contains(&self.pcb_ui.terminal.to_lowercase())
                {
                    continue;
                }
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

impl DesktopApp {
    pub(super) fn select_net_ids(&mut self, nets: HashSet<Id>) {
        let Some(s) = &self.state else {
            return;
        };
        // Net commands are explicit even on an unrouted board, where the
        // only local objects can be pads. Do not infer pin picks from them.
        self.documents.cross.suppress = true;
        if self.preferences.cross_select
            && self.preferences.cross.nets
            && !self.preferences.cross.reposition
        {
            self.tool = Tool::Select;
            self.select_networks(true, nets, None);
            self.reveal(PanelTab::Properties);
            return;
        }
        let ids = eda_engine::queries::net_objects(&s.pcb, &nets);
        self.selection.replace(None);
        self.selection.ids = ids;
        self.tool = Tool::Select;
        self.status = format!(
            "Selected {} electrical objects in {} nets",
            self.selection.ids.len(),
            nets.len()
        );
        self.reveal(PanelTab::Properties);
    }
    pub(super) fn net_name_dialog(&mut self, ctx: &egui::Context) {
        let (Some(query), Some(state)) = (&mut self.net_name_query, &self.state) else {
            return;
        };
        let mut pick = None;
        let dialog = surface::dialog(ctx, "select_net_name").show(ctx, |ui| {
            let components = self.tool == Tool::UnrouteComponent;
            ui.heading(if components { "Designator" } else { "Net Name" });
            let edit = ui.add(egui::TextEdit::singleline(query).hint_text(if components {
                "Designator or ? for all components"
            } else {
                "Net name or ? for all nets"
            }));
            if ctx.memory(|m| m.focused().is_none()) {
                edit.request_focus();
            }
            let sensitive = !components && state.manifest.exact_names();
            let key = |name: &str| {
                if sensitive {
                    name.to_owned()
                } else {
                    name.to_lowercase()
                }
            };
            let q = key(if sensitive { query } else { query.trim() });
            let mut choices: Vec<(Id, &str)> = if components {
                state
                    .pcb
                    .components
                    .iter()
                    .map(|c| (c.id, c.designator.as_str()))
                    .collect()
            } else {
                state
                    .pcb
                    .nets
                    .iter()
                    .map(|n| (n.id, n.name.as_str()))
                    .collect()
            };
            choices.retain(|(_, name)| q == "?" || key(name).contains(&q));
            choices.sort_by_key(|(_, name)| *name);
            let exact = choices.iter().filter(|(_, name)| key(name) == q).count();
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !q.is_empty() && q != "?" {
                if exact == 1 {
                    pick = choices.iter().find(|(_, name)| key(name) == q).map(|v| v.0);
                } else if let [(id, _)] = choices.as_slice() {
                    pick = Some(*id);
                }
            }
            if choices.is_empty() {
                ui.label("No matching names");
            } else if choices.len() > 1 && exact != 1 {
                ui.label("Choose a row or narrow the search");
            }
            egui::ScrollArea::vertical()
                .max_height(240.)
                .show(ui, |ui| {
                    for &(id, name) in &choices {
                        if ui.button(name).clicked() {
                            pick = Some(id);
                        }
                    }
                });
            if ui.button("Cancel").clicked() {
                ui.close();
            }
        });
        if let Some(id) = pick {
            self.net_name_query = None;
            match self.tool {
                Tool::Unroute => self.request_unroute(Some(id)),
                Tool::UnrouteComponent => self.request_component_unroute(id),
                Tool::CleanNet => self.clean_tracks(Some(id)),
                _ => self.select_net_ids(HashSet::from([id])),
            }
        } else if dialog.should_close() {
            self.net_name_query = None;
            self.tool = Tool::Select;
        }
    }
}
