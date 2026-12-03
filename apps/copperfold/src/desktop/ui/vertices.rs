use super::*;

pub(super) struct Vertices {
    original: eda_model::Wire,
    rows: Vec<Coordinate>,
    selected: usize,
}
impl From<&eda_model::Wire> for Vertices {
    fn from(w: &eda_model::Wire) -> Self {
        Self {
            original: w.clone(),
            rows: w
                .vertices
                .iter()
                .map(|p| Coordinate {
                    x: selection::width_mm(p.x),
                    y: selection::width_mm(p.y),
                    unit: Unit::Millimeter,
                })
                .collect(),
            selected: 0,
        }
    }
}
impl DesktopApp {
    pub(super) fn vertex_dialog(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.wire_vertices else {
            return;
        };
        let current = self
            .state
            .as_ref()
            .and_then(|s| s.schematic.wires.iter().find(|w| w.id == d.original.id));
        let mut command = None;
        let dialog = egui::Modal::new(egui::Id::unique("wire_vertex_editor")).show(ctx, |ui| {
            ui.set_min_width(360.0);
            ui.heading("Wire Vertices");
            if current != Some(&d.original) {
                ui.label("The wire changed while editing.");
                if let Some(w) = current
                    && ui.button("Reload Wire").clicked()
                {
                    *d = w.into();
                }
            }
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    egui::Grid::new("wire_points")
                        .min_col_width(95.0)
                        .striped(true)
                        .show(ui, |ui| {
                            for name in ["Index", "X (mm)", "Y (mm)"] {
                                ui.strong(name);
                            }
                            ui.end_row();
                            for (i, point) in d.rows.iter_mut().enumerate() {
                                ui.selectable_value(&mut d.selected, i, (i + 1).to_string());
                                for value in [&mut point.x, &mut point.y] {
                                    if ui
                                        .add(egui::TextEdit::singleline(value).desired_width(95.0))
                                        .has_focus()
                                    {
                                        d.selected = i;
                                    }
                                }
                                ui.end_row();
                            }
                        });
                });
            ui.horizontal(|ui| {
                if ui.button("Add").clicked() {
                    let pos = d.selected;
                    d.rows.insert(pos + 1, d.rows[pos].clone());
                    d.selected += 1;
                }
                if ui
                    .add_enabled(d.rows.len() > 2, egui::Button::new("Remove"))
                    .clicked()
                {
                    d.rows.remove(d.selected);
                    d.selected = d.selected.min(d.rows.len() - 1);
                }
            });
            let points = d
                .rows
                .iter()
                .map(Coordinate::to_native)
                .collect::<Result<Vec<_>, _>>();
            let valid = points
                .as_ref()
                .is_ok_and(|p| eda_engine::connectivity::valid_wire(p));
            if !valid {
                ui.label("Enter distinct adjacent vertices joined horizontally or vertically.");
            }
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
                if ui
                    .add_enabled(
                        valid
                            && current == Some(&d.original)
                            && points.as_ref().ok() != Some(&d.original.vertices),
                        egui::Button::new("Apply Vertices"),
                    )
                    .clicked()
                {
                    command = Some(Command::SetWireVertices {
                        wire_id: d.original.id,
                        vertices: d.rows.clone(),
                    });
                    ui.close();
                }
            });
        });
        if dialog.should_close() {
            self.wire_vertices = None;
        }
        if let Some(c) = command {
            self.execute(c);
        }
    }
}
