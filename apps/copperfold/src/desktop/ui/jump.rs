use super::*;
use crate::desktop::surface;

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Destination {
    #[default]
    Component,
    Pad,
    Location,
}
#[derive(Default)]
pub(super) struct Jump {
    pub(super) open: bool,
    mode: Destination,
    query: String,
    x: String,
    y: String,
    mils: bool,
    focus: bool,
}
impl DesktopApp {
    pub(super) fn open_jump(&mut self) {
        self.jump = Jump {
            open: true,
            focus: true,
            ..Default::default()
        };
    }
    pub(super) fn jump_dialog(&mut self, ctx: &egui::Context) {
        if !self.jump.open {
            return;
        }
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let mut destination = None;
        let dialog = surface::dialog(ctx, "jump_destination").show(ctx, |ui| {
            surface::title(ui, "Jump", surface::Size::Form);
            ui.horizontal(|ui| {
                for (mode, title) in [
                    (Destination::Component, "Component"),
                    (Destination::Pad, "Pad"),
                    (Destination::Location, "Location"),
                ] {
                    if (mode != Destination::Pad || self.tab == Tab::Pcb)
                        && ui
                            .selectable_value(&mut self.jump.mode, mode, title)
                            .clicked()
                    {
                        self.jump.focus = true;
                        self.jump.query.clear();
                    }
                }
            });
            if self.jump.mode == Destination::Location {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.jump.mils, false, "mm");
                    ui.radio_value(&mut self.jump.mils, true, "mil");
                });
                ui.label("X");
                let edit = ui.text_edit_singleline(&mut self.jump.x);
                if self.jump.focus {
                    edit.request_focus();
                    self.jump.focus = false;
                }
                ui.label("Y");
                ui.text_edit_singleline(&mut self.jump.y);
                let point = Coordinate {
                    x: self.jump.x.clone(),
                    y: self.jump.y.clone(),
                    unit: if self.jump.mils {
                        Unit::Mil
                    } else {
                        Unit::Millimeter
                    },
                }
                .to_native()
                .ok();
                if let Some(p) = point
                    && (ui.button("Jump to Location").clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    destination = Some((None, p));
                }
            } else {
                ui.label(if self.jump.mode == Destination::Pad {
                    "Component-Pad"
                } else {
                    "Component designator"
                });
                let edit = ui.text_edit_singleline(&mut self.jump.query);
                if self.jump.focus {
                    edit.request_focus();
                    self.jump.focus = false;
                }
                let mut rows: Vec<(String, Id)> = if self.jump.mode == Destination::Pad {
                    state
                        .pcb
                        .pads
                        .iter()
                        .filter_map(|pad| {
                            state
                                .pcb
                                .components
                                .iter()
                                .find(|p| p.id == pad.component_id)
                                .map(|p| (format!("{}-{}", p.designator, pad.number), pad.id))
                        })
                        .collect()
                } else if self.tab.is_schematic() {
                    state
                        .schematic
                        .components
                        .iter()
                        .map(|p| (p.designator.clone(), p.id))
                        .collect()
                } else {
                    state
                        .pcb
                        .components
                        .iter()
                        .map(|p| (p.designator.clone(), p.id))
                        .collect()
                };
                let query = self.jump.query.trim().to_lowercase();
                rows.retain(|(name, _)| query == "?" || name.to_lowercase().contains(&query));
                rows.sort();
                if rows.is_empty() {
                    ui.label("No matching object");
                }
                egui::ScrollArea::vertical()
                    .max_height(180.)
                    .show(ui, |ui| {
                        for (name, id) in &rows {
                            if (ui.selectable_label(false, name).clicked()
                                || (ui.input(|i| i.key_pressed(egui::Key::Enter))
                                    && (rows.len() == 1 || name.eq_ignore_ascii_case(&query))))
                                && let Some(p) = object_position(state, self.tab, *id)
                            {
                                destination = Some((Some(*id), p));
                                break;
                            }
                        }
                    });
            }
            if ui.button("Cancel").clicked() {
                ui.close();
            }
        });
        if let Some((id, p)) = destination {
            self.selection.replace(id);
            self.focused = Some((self.tab, p));
            self.jump_marker = Some((self.tab, p));
            self.jump.open = false;
        } else if dialog.should_close() {
            self.jump.open = false;
        }
    }
}
