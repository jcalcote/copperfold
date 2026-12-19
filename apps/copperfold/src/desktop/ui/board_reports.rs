use super::*;
use crate::desktop::surface;

impl DesktopApp {
    pub(super) fn board_report_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_board_report {
            return;
        }
        let Some(state) = &self.state else {
            return;
        };
        let text = eda_engine::board_report::board_information(state);
        let modal = surface::dialog(ctx, "board_information").show(ctx, |ui| {
            surface::title(ui, "Board Information", surface::Size::Review);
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
        let mut follow = None;
        let old_units = self.report_mils;
        let modal = surface::dialog(ctx, "net_status_report").show(ctx, |ui| {
            surface::title(ui, "Netlist Status", surface::Size::Review);
            ui.horizontal(|ui| {
                ui.label("Planar track length");
                ui.selectable_value(&mut self.report_mils, false, "mm");
                ui.selectable_value(&mut self.report_mils, true, "mil");
            });
            let (headers, rows) = net_status_rows(state, self.report_mils);
            let mut table = headers.join("\t");
            table.push('\n');
            egui::ScrollArea::vertical()
                .max_height(340.)
                .show(ui, |ui| {
                    egui::Grid::new("net_status").striped(true).show(ui, |ui| {
                        for title in headers {
                            ui.strong(title);
                        }
                        ui.end_row();
                        for (id, cells) in rows {
                            if ui.link(&cells[0]).clicked() {
                                follow = Some(id);
                                ui.close();
                            }
                            table.push_str(&cells.join("\t"));
                            table.push('\n');
                            for value in &cells[1..] {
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
        if old_units != self.report_mils {
            self.generate_net_status();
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
        let mut layers = [(0usize, 0.); 64];
        for t in state.pcb.tracks.iter().filter(|t| selected.contains(&t.id)) {
            let item = &mut layers[t.layer.bit().trailing_zeros() as usize];
            item.0 += 1;
            item.1 += eda_engine::board_report::track_length_mm(t);
        }
        let modal = surface::dialog(ctx, "selected_length").show(ctx, |ui| {
            surface::title(ui, "Measure Selected Objects", surface::Size::Form);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.report_mils, false, "mm");
                ui.selectable_value(&mut self.report_mils, true, "mil");
            });
            let (scale, unit) = if self.report_mils {
                (1. / 0.0254, "mil")
            } else {
                (1., "mm")
            };
            let count = layers.iter().map(|p| p.0).sum::<usize>();
            let total = layers.iter().map(|p| p.1).sum::<f64>() * scale;
            ui.strong(format!("{count} tracks · {total:.3} {unit}"));
            for l in state.pcb.board.layers() {
                let (n, length) = layers[l.bit().trailing_zeros() as usize];
                let name = state.pcb.board.title(l);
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

fn net_status_rows(state: &ProjectState, mils: bool) -> (Vec<String>, Vec<(Id, Vec<String>)>) {
    let (factor, unit) = if mils {
        (1. / 0.0254, "mil")
    } else {
        (1., "mm")
    };
    let layers = state.pcb.board.layers();
    let mut headers = vec!["Net".into(), "Pads".into(), "Vias".into()];
    for &l in &layers {
        let title = state.pcb.board.title(l);
        headers.push(format!(
            "{} ({unit})",
            title.strip_suffix(" Layer").unwrap_or(&title)
        ));
    }
    headers.push(format!("Total ({unit})"));
    let mut totals: std::collections::HashMap<Id, (Vec<f64>, usize)> = Default::default();
    for track in &state.pcb.tracks {
        if let Some(i) = layers.iter().position(|&l| l == track.layer) {
            let row = &mut totals.entry(track.net_id).or_default().0;
            row.resize(layers.len(), 0.);
            row[i] += eda_engine::board_report::track_length_mm(track) * factor;
        }
    }
    for via in &state.pcb.vias {
        totals.entry(via.net_id).or_default().1 += 1;
    }
    let mut rows: Vec<_> = state
        .pcb
        .nets
        .iter()
        .map(|net| {
            let (mut values, vias) = totals.remove(&net.id).unwrap_or_default();
            values.resize(layers.len(), 0.);
            values.push(values.iter().sum());
            let mut cells = vec![
                net.name.clone(),
                net.member_pad_ids.len().to_string(),
                vias.to_string(),
            ];
            cells.extend(values.iter().map(|n| format!("{n:.3}")));
            (net.id, cells)
        })
        .collect();
    rows.sort_by(|a, b| a.1[0].cmp(&b.1[0]));
    (headers, rows)
}

fn write_net_status(
    state: &ProjectState,
    mils: bool,
    directory: &std::path::Path,
) -> std::io::Result<std::path::PathBuf> {
    use std::io::Write;
    let (headers, rows) = net_status_rows(state, mils);
    std::fs::create_dir_all(directory)?;
    let path = directory.join("Netlist Status.html");
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    writeln!(
        file,
        "<!doctype html><html lang=en><meta charset=utf-8><title>Netlist Status</title><h1>Netlist Status</h1><table><thead><tr>"
    )?;
    for heading in headers {
        write!(
            file,
            "<th>{}</th>",
            heading
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        )?;
    }
    writeln!(file, "</tr></thead><tbody>")?;
    for (_, row) in rows {
        write!(file, "<tr>")?;
        for cell in row {
            let escaped = cell
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            write!(file, "<td>{escaped}</td>")?;
        }
        writeln!(file, "</tr>")?;
    }
    writeln!(file, "</tbody></table></html>")?;
    file.persist(&path)?;
    Ok(path)
}

impl DesktopApp {
    pub(super) fn generate_net_status(&mut self) {
        if let (Some(state), Some(dir)) = (&self.state, self.client.record.manifest_path.parent()) {
            self.status = match write_net_status(state, self.report_mils, &dir.join("Reports")) {
                Ok(path) => format!("Wrote {}", path.display()),
                Err(error) => format!("Could not write Netlist Status report: {error}"),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_report_escapes_net_names_and_replaces_units() {
        let mut state = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )
        .unwrap();
        state.pcb.nets[0].name = "IN<&>".into();
        let dir = tempfile::tempdir().unwrap();
        for mils in [false, true] {
            let path = write_net_status(&state, mils, dir.path()).unwrap();
            let html = std::fs::read_to_string(path).unwrap();
            assert!(html.contains("<td>IN&lt;&amp;&gt;</td>"));
            assert_eq!(html.matches("<td>").count(), 6 * state.pcb.nets.len());
            assert_eq!(html.contains("Top (mm)"), !mils);
        }
    }
}
