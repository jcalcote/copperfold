use super::*;
use crate::desktop::surface;
use eda_engine::alignment::{Arrangement, Axis};
pub(super) struct Draft {
    plan: Arrangement,
    revision: ProjectRevision,
    message: String,
}
fn label(axis: Axis, x: bool, pcb: bool) -> &'static str {
    match (axis, x) {
        (Axis::Unchanged, _) => "No change",
        (Axis::Grid, _) => "Align to grid",
        (Axis::Space, _) => "Space equally",
        (Axis::Center, _) => "Center",
        (Axis::Minimum, true) => "Left",
        (Axis::Maximum, true) => "Right",
        (Axis::Minimum, false) => {
            if pcb {
                "Bottom"
            } else {
                "Top"
            }
        }
        (Axis::Maximum, false) => {
            if pcb {
                "Top"
            } else {
                "Bottom"
            }
        }
    }
}
impl DesktopApp {
    pub(super) fn align_key(&mut self, ui: &egui::Ui) -> bool {
        use Axis::*;
        use egui::Key::{B, D, H, L, R, T, V};
        let (Some(s), Some(revision)) = (&self.state, self.revision) else {
            return false;
        };
        for (key, horizontal, vertical) in [
            (L, Minimum, Unchanged),
            (R, Maximum, Unchanged),
            (T, Unchanged, Minimum),
            (B, Unchanged, Maximum),
            (H, Space, Unchanged),
            (V, Unchanged, Space),
            (D, Grid, Grid),
        ] {
            if key == V && self.tab.is_schematic() {
                continue;
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, key))
            {
                self.arrangement = Some(Draft {
                    revision,
                    message: String::new(),
                    plan: Arrangement {
                        document_id: if self.tab == Tab::Pcb {
                            s.pcb.id
                        } else {
                            s.schematic.id
                        },
                        component_ids: self.selection.ids.clone(),
                        reference: self.selection.ids.first().copied(),
                        horizontal,
                        vertical: if self.tab == Tab::Pcb {
                            match vertical {
                                Minimum => Maximum,
                                Maximum => Minimum,
                                v => v,
                            }
                        } else {
                            vertical
                        },
                        grid: grid_native_step(self.grid),
                        drag_copper: self.tab == Tab::Pcb && self.connected_tracks,
                    },
                });
                return true;
            }
        }
        false
    }
    pub(super) fn align_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Align", |ui| {
            let Some(s) = &self.state else {
                return;
            };
            let pcb = self.tab == Tab::Pcb;
            let selected = &self.selection.ids;
            let count = if pcb {
                s.pcb
                    .components
                    .iter()
                    .filter(|p| self.selection.contains(p.id))
                    .count()
            } else {
                s.schematic
                    .components
                    .iter()
                    .filter(|p| self.selection.contains(p.id))
                    .count()
            };
            if count == 0 || count != selected.len() {
                ui.label("Select components to align.");
                return;
            }
            let (top, bottom) = if pcb {
                (Axis::Maximum, Axis::Minimum)
            } else {
                (Axis::Minimum, Axis::Maximum)
            };
            for (name, x, y, min) in [
                ("Align Objects…", Axis::Unchanged, Axis::Unchanged, 2),
                ("Align Left", Axis::Minimum, Axis::Unchanged, 2),
                ("Align Right", Axis::Maximum, Axis::Unchanged, 2),
                ("Align Top", Axis::Unchanged, top, 2),
                ("Align Bottom", Axis::Unchanged, bottom, 2),
                ("Align Horizontal Centers", Axis::Center, Axis::Unchanged, 2),
                ("Align Vertical Centers", Axis::Unchanged, Axis::Center, 2),
                ("Distribute Horizontally", Axis::Space, Axis::Unchanged, 3),
                ("Distribute Vertically", Axis::Unchanged, Axis::Space, 3),
                ("Align to Grid", Axis::Grid, Axis::Grid, 1),
            ] {
                if ui
                    .add_enabled(count >= min, egui::Button::new(name))
                    .clicked()
                {
                    if let Some(revision) = self.revision {
                        self.arrangement = Some(Draft {
                            revision,
                            message: String::new(),
                            plan: Arrangement {
                                document_id: if pcb { s.pcb.id } else { s.schematic.id },
                                component_ids: selected.clone(),
                                reference: selected.first().copied(),
                                horizontal: x,
                                vertical: y,
                                grid: grid_native_step(self.grid),
                                drag_copper: self.connected_tracks,
                            },
                        });
                    }
                    ui.close();
                }
            }
        });
    }
    pub(super) fn align_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.arrangement.take() else {
            return;
        };
        let Some(s) = self.state.as_ref() else {
            return;
        };
        let pcb = d.plan.document_id == s.pcb.id;
        if pcb && self.selection.ids != d.plan.component_ids
            || pcb != (self.tab == Tab::Pcb)
            || Some(d.revision) != self.revision
        {
            self.status="Alignment closed because its source document changed. Select the components again.".into();
            return;
        }
        let mut apply = false;
        let modal = surface::dialog(ctx, "placement_alignment").show(ctx, |ui| {
            surface::title(ui, "Align Objects", surface::Size::Form);
            if !pcb {
                ui.label("Move leaves wires in place and may disconnect pins.");
            }
            ui.horizontal(|ui| {
                for (x, mode) in [
                    (true, &mut d.plan.horizontal),
                    (false, &mut d.plan.vertical),
                ] {
                    ui.label(if x { "Horizontal" } else { "Vertical" });
                    egui::ComboBox::from_id_salt(("align", x))
                        .selected_text(label(*mode, x, pcb))
                        .show_ui(ui, |ui| {
                            for a in [
                                Axis::Unchanged,
                                Axis::Minimum,
                                Axis::Center,
                                Axis::Maximum,
                                Axis::Space,
                                Axis::Grid,
                            ] {
                                ui.selectable_value(mode, a, label(a, x, pcb));
                            }
                        });
                }
            });
            if [d.plan.horizontal, d.plan.vertical].contains(&Axis::Center) {
                let names: HashMap<_, _> = if pcb {
                    s.pcb
                        .components
                        .iter()
                        .map(|c| (c.id, &c.designator))
                        .collect()
                } else {
                    s.schematic
                        .components
                        .iter()
                        .map(|c| (c.id, &c.designator))
                        .collect()
                };
                egui::ComboBox::from_label("Reference component")
                    .selected_text(
                        d.plan
                            .reference
                            .and_then(|id| names.get(&id))
                            .map_or("Select", |n| n.as_str()),
                    )
                    .show_ui(ui, |ui| {
                        for id in &d.plan.component_ids {
                            if let Some(name) = names.get(id) {
                                ui.selectable_value(
                                    &mut d.plan.reference,
                                    Some(*id),
                                    name.as_str(),
                                );
                            }
                        }
                    });
            }
            if pcb {
                ui.checkbox(&mut d.plan.drag_copper, "Drag connected tracks");
            }
            let preview = d.plan.preview(s);
            let mut changed = false;
            match preview {
                Ok(rows) => {
                    egui::ScrollArea::vertical()
                        .max_height(240.)
                        .show(ui, |ui| {
                            egui::Grid::new("alignment_moves")
                                .striped(true)
                                .show(ui, |ui| {
                                    for h in ["Component", "X (mm)", "Y (mm)", "ΔX (mm)", "ΔY (mm)"]
                                    {
                                        ui.strong(h);
                                    }
                                    ui.end_row();
                                    for r in rows {
                                        ui.label(r.name);
                                        ui.label(selection::width_mm(r.after.x));
                                        ui.label(selection::width_mm(r.after.y));
                                        ui.label(format!(
                                            "{:.8}",
                                            (i128::from(r.after.x) - i128::from(r.before.x)) as f64
                                                * 0.00000254
                                        ));
                                        ui.label(format!(
                                            "{:.8}",
                                            (i128::from(r.after.y) - i128::from(r.before.y)) as f64
                                                * 0.00000254
                                        ));
                                        ui.end_row();
                                        changed |= r.after != r.before;
                                    }
                                });
                        });
                }
                Err(_) => {
                    ui.label(
                        "Choose an alignment. Equal spacing requires at least three components.",
                    );
                }
            }
            if !d.message.is_empty() {
                ui.colored_label(Color32::LIGHT_RED, &d.message);
            }
            ui.horizontal(|ui| {
                apply = ui
                    .add_enabled(changed, egui::Button::new("Apply"))
                    .clicked();
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        if apply {
            if self.execute_result(Command::ArrangeComponents {
                arrangement: d.plan.clone(),
            }) {
                return;
            }
            d.message = self.status.clone();
        }
        if !modal.should_close() {
            self.arrangement = Some(d);
        }
    }
}
