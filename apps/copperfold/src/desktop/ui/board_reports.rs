use super::*;

impl DesktopApp {
    pub(super) fn board_report_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_board_report {
            return;
        }
        let Some(state) = &self.state else {
            return;
        };
        let text = eda_engine::board_report::board_information(state);
        let modal = egui::Modal::new(egui::Id::unique("board_information")).show(ctx, |ui| {
            ui.heading("Board Information");
            ui.monospace(&text);
            ui.horizontal(|ui| {
                if ui.button("Copy Report").clicked() {
                    ctx.copy_text(text);
                }
                if ui.button("Close").clicked() {
                    ui.close();
                }
            });
        });
        if modal.should_close() {
            self.show_board_report = false;
        }
    }
}

impl DesktopApp {
    pub(super) fn net_status_dialog(&mut self, ctx: &egui::Context) {
        if !self.net_status_open {
            return;
        }
        let Some(state) = &self.state else {
            return;
        };
        let mut nets: Vec<_> = state.pcb.nets.iter().collect();
        nets.sort_by_key(|n| &n.name);
        let mut follow = None;
        let modal = egui::Modal::new(egui::Id::unique("net_status_report")).show(ctx, |ui| {
            ui.heading("Netlist Status");
            ui.horizontal(|ui| {
                ui.label("Planar track length");
                ui.selectable_value(&mut self.report_mils, false, "mm");
                ui.selectable_value(&mut self.report_mils, true, "mil");
            });
            let factor = if self.report_mils { 1. / 0.0254 } else { 1. };
            let unit = if self.report_mils { "mil" } else { "mm" };
            let mut table =
                format!("Net\tPads\tVias\tTop ({unit})\tBottom ({unit})\tTotal ({unit})\n");
            egui::ScrollArea::vertical()
                .max_height(340.)
                .show(ui, |ui| {
                    egui::Grid::new("net_status").striped(true).show(ui, |ui| {
                        for title in ["Net", "Pads", "Vias", "Top", "Bottom", "Total"] {
                            ui.strong(title);
                        }
                        ui.end_row();
                        for n in nets {
                            if ui.link(&n.name).clicked() {
                                follow = Some(n.id);
                                ui.close();
                            }
                            let vias = state.pcb.vias.iter().filter(|v| v.net_id == n.id).count();
                            let mut length = [0.; 2];
                            for track in state.pcb.tracks.iter().filter(|t| t.net_id == n.id) {
                                length[usize::from(track.layer == Layer::BottomCopper)] +=
                                    eda_engine::board_report::track_length_mm(track) * factor;
                            }
                            let cells = [
                                n.member_pad_ids.len().to_string(),
                                vias.to_string(),
                                format!("{:.3}", length[0]),
                                format!("{:.3}", length[1]),
                                format!("{:.3}", length.iter().sum::<f64>()),
                            ];
                            table.push_str(&format!("{}\t{}\n", n.name, cells.join("\t")));
                            for value in cells {
                                ui.label(value);
                            }
                            ui.end_row();
                        }
                    })
                });
            ui.horizontal(|ui| {
                if ui.button("Copy Table").clicked() {
                    ctx.copy_text(table);
                }
                if ui.button("Close").clicked() {
                    ui.close();
                }
            });
        });
        if modal.should_close() {
            self.net_status_open = false;
        }
        if let Some(id) = follow {
            self.net_status_open = false;
            self.highlight_net = Some(id);
            self.board_net_search.clear();
            self.panel_mode = holes::PcbPanelMode::Nets;
            self.reveal(PanelTab::Pcb);
        }
    }
}

impl DesktopApp {
    pub(super) fn selected_length_dialog(&mut self, ctx: &egui::Context) {
        if !self.measure_selection {
            return;
        }
        let Some(state) = &self.state else {
            return;
        };
        let selected: HashSet<_> = self.selection.ids.iter().copied().collect();
        let mut layers = [(0, 0.); 2];
        for t in state.pcb.tracks.iter().filter(|t| selected.contains(&t.id)) {
            let item = &mut layers[usize::from(t.layer == Layer::BottomCopper)];
            item.0 += 1;
            item.1 += eda_engine::board_report::track_length_mm(t);
        }
        let modal = egui::Modal::new(egui::Id::unique("selected_length")).show(ctx, |ui| {
            ui.heading("Measure Selected Objects");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.report_mils, false, "mm");
                ui.selectable_value(&mut self.report_mils, true, "mil");
            });
            let (scale, unit) = if self.report_mils {
                (1. / 0.0254, "mil")
            } else {
                (1., "mm")
            };
            let count = layers[0].0 + layers[1].0;
            let total = (layers[0].1 + layers[1].1) * scale;
            ui.strong(format!("{count} tracks · {total:.3} {unit}"));
            for ((n, length), name) in layers.into_iter().zip(["Top", "Bottom"]) {
                if n != 0 {
                    ui.label(format!(
                        "{name} copper · {n} tracks · {:.3} {unit}",
                        length * scale
                    ));
                }
            }
            if selected.len() != count {
                ui.label(format!(
                    "{} selected objects have no track length",
                    selected.len() - count
                ));
            }
            if ui.button("Close").clicked() {
                ui.close();
            }
        });
        if modal.should_close() {
            self.measure_selection = false;
        }
    }
}
