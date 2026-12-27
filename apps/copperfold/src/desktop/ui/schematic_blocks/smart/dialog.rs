use super::*;
use egui::{Button, ComboBox, Frame, ScrollArea, TextEdit, Ui};

fn field(ui: &mut Ui, name: &str, value: &mut String) {
    ui.horizontal(|ui| {
        ui.label(name);
        ui.add(TextEdit::singleline(value).desired_width(88.));
    });
}
fn choice(ui: &mut Ui, name: &str, index: &mut usize, values: &[&str]) {
    ui.horizontal(|ui| {
        ui.label(name);
        ComboBox::from_id_salt(name)
            .selected_text(values[*index])
            .width(125.)
            .show_ui(ui, |ui| {
                for (i, &v) in values.iter().enumerate() {
                    ui.selectable_value(index, i, v);
                }
            });
    });
}
fn band(ui: &mut Ui, title: &str) {
    Frame::new()
        .fill(ui.visuals().widgets.inactive.weak_bg_fill)
        .inner_margin(4)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.strong(title);
        });
}
impl Draft {
    fn sources(&mut self, ui: &mut Ui) {
        for plain in [false, true] {
            band(
                ui,
                if plain {
                    "System Clipboard"
                } else {
                    "Schematic Clipboard"
                },
            );
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label("Object");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label("Count");
                    });
                });
                ui.separator();
                let counts = if plain {
                    let mut counts = BTreeMap::new();
                    if !self.external.is_empty() {
                        counts.insert(Kind::Plain, self.external.lines().count());
                    }
                    counts
                } else {
                    self.native.counts()
                };
                if counts.is_empty() {
                    ui.weak("No source");
                }
                for (k, n) in counts {
                    let mut checked = self.chosen.contains(&k);
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut checked, k.title()).changed() {
                            if checked {
                                if plain {
                                    self.chosen.clear()
                                } else {
                                    self.chosen.remove(&Kind::Plain);
                                }
                                self.chosen.insert(k);
                            } else {
                                self.chosen.remove(&k);
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(n.to_string());
                        });
                    });
                }
            });
        }
        ui.weak("Choose one clipboard. Copy entries first, then select their new sheet symbol.");
    }
    fn actions(&mut self, ui: &mut Ui, mils: bool) {
        use Output::*;
        band(ui, "Paste As");
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ScrollArea::vertical()
                .id_salt("actions")
                .max_height(186.)
                .show(ui, |ui| {
                    for output in [
                        Original, Label, Port, Entry, All, PortWire, LabelWire, Text, Frame,
                    ] {
                        let allowed = self.compatible(output);
                        let button = Button::selectable(output == self.opt.output, output.title())
                            .min_size(Vec2::new(ui.available_width(), 18.));
                        if ui
                            .add_enabled(allowed.is_ok(), button)
                            .on_disabled_hover_text(allowed.err().unwrap_or(""))
                            .clicked()
                        {
                            self.opt.output = output
                        }
                    }
                    for (name, why) in [
                        ("Off-Sheet Connectors", "No flat connector · DC-500"),
                        ("Notes", "Collapsible notes · DC-318"),
                        (
                            "Images / Tables",
                            "External image and table import · DC-501",
                        ),
                        (
                            "Parts / Library Pins",
                            "Part resolution and secondary numbering · DC-502",
                        ),
                        ("Harness Entries", "Harness generation · DC-503"),
                    ] {
                        ui.add_enabled(false, Button::selectable(false, name))
                            .on_disabled_hover_text(why);
                    }
                });
        });
        band(ui, "Options");
        let o = &mut self.opt;
        if o.output == Original {
            ui.weak("No options available");
            return;
        }
        ui.horizontal(|ui| {
            ui.radio_value(&mut o.alpha, false, "By Location");
            ui.radio_value(&mut o.alpha, true, "Alpha-Numeric");
        });
        if o.output != Frame {
            let adjustable =
                self.chosen.contains(&Kind::Plain) || o.alpha || o.output == Entry || o.signal == 1;
            ui.add_enabled_ui(adjustable, |ui| field(ui, "Pitch (grids)", &mut o.pitch))
                .response
                .on_disabled_hover_text("By Location uses the original spacing");
        }
        if !o.output.text() {
            choice(
                ui,
                "Signal Names",
                &mut o.signal,
                &[
                    "Keep",
                    "Expand Buses",
                    "Group · lower first",
                    "Group · higher first",
                    "Inverse Bus Indices",
                ],
            );
            if o.output.port() || o.output == Entry {
                choice(
                    ui,
                    "I/O",
                    &mut o.io,
                    &["Keep", "Unspecified", "Input", "Output", "Bidirectional"],
                );
            }
            if o.output.port() {
                choice(
                    ui,
                    "Port Length",
                    &mut o.port_size,
                    &["Default", "Widest", "Individual fit"],
                );
            }
            if o.output == Entry {
                ui.checkbox(&mut o.same, "Same Side");
                ui.add_enabled_ui(o.same, |ui| {
                    choice(ui, "Side", &mut o.side, &["Left", "Right", "Top", "Bottom"])
                });
            }
            if o.output.wire() {
                field(
                    ui,
                    if mils {
                        "Wire Length (mil)"
                    } else {
                        "Wire Length (mm)"
                    },
                    &mut o.length,
                )
            }
        } else if o.output == Frame {
            choice(
                ui,
                "Frame Size",
                &mut o.frame,
                &["Default", "Fit", "Aspect Ratio"],
            );
            ui.add_enabled_ui(o.frame == 2, |ui| field(ui, "Width / Height", &mut o.ratio));
        }
    }
    fn array(&mut self, ui: &mut Ui, mils: bool) {
        band(ui, "Paste Array");
        let a = &mut self.opt.array;
        ui.checkbox(&mut a.enabled, "Enable Paste Array");
        ui.add_enabled_ui(a.enabled, |ui| {
            for (name, n, d) in [
                ("Columns", &mut a.cols, &mut a.x),
                ("Rows", &mut a.rows, &mut a.y),
            ] {
                ui.separator();
                ui.strong(name);
                field(ui, "Count", n);
                field(
                    ui,
                    if mils {
                        "Spacing (mil)"
                    } else {
                        "Spacing (mm)"
                    },
                    d,
                );
            }
            ui.separator();
            ui.strong("Text Increment");
            choice(
                ui,
                "Direction",
                &mut a.order,
                &["None", "Horizontal First", "Vertical First"],
            );
            ui.add_enabled_ui(a.order != 0, |ui| {
                field(ui, "Primary", &mut a.step);
                ui.checkbox(&mut a.strip, "Remove Leading Zeroes");
            });
            ui.add_enabled(false, Button::new("Secondary · library only"))
                .on_disabled_hover_text("Library pin numbering · DC-502");
        });
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn smart_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.block_editor.dialog.take() else {
            return;
        };
        let size = ctx.content_rect().size();
        let width = (size.x - 48.).clamp(220., 824.);
        let mut apply = None;
        let mils = self.preferences.wiring.mils;
        let mut cancel = false;
        let focused = ctx.text_edit_focused();
        let modal = surface::dialog(ctx, "schematic smart paste").show(ctx, |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.add_space((width - 96.) * 0.5);
                ui.heading("Smart Paste");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    cancel = ui.button("×").on_hover_text("Close (Esc)").clicked();
                });
            });
            ui.separator();
            ScrollArea::both()
                .id_salt("options")
                .max_height((size.y - 225.).clamp(110., 410.))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(205.);
                            draft.sources(ui);
                        });
                        ui.vertical(|ui| {
                            ui.set_width(291.);
                            draft.actions(ui, mils);
                        });
                        ui.vertical(|ui| {
                            ui.set_width(248.);
                            draft.array(ui, mils);
                        });
                    });
                });
            let plan = self.paste_plan(&draft);
            band(ui, "Summary");
            ScrollArea::vertical()
                .id_salt("summary")
                .max_height(78.)
                .auto_shrink([false, false])
                .show(ui, |ui| match &plan {
                    Err(e) => {
                        ui.colored_label(ui.visuals().error_fg_color, e);
                    }
                    Ok(p) => {
                        ui.label(&p.summary);
                        if let (Some(first), Some(last)) = (p.names.first(), p.names.last()) {
                            if p.names.len() > 12 {
                                ui.label(format!("First {} · Last {}", brief(first), brief(last)));
                            }
                            ui.label(
                                p.names
                                    .iter()
                                    .map(|n| brief(n))
                                    .collect::<Vec<_>>()
                                    .join("  ·  "),
                            );
                        }
                    }
                });
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                cancel |= ui.add_sized([85., 24.], Button::new("Cancel")).clicked();
                let ok = ui.add_enabled(
                    plan.is_ok(),
                    Button::new("OK").min_size(Vec2::new(85., 24.)),
                );
                if ok.clicked()
                    || !focused
                        && !ctx.text_edit_focused()
                        && !egui::Popup::is_any_open(ctx)
                        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
                {
                    apply = plan.ok()
                }
            });
        });
        if cancel || modal.should_close() {
            self.status = "Smart Paste canceled".into();
            return;
        }
        if let Some(p) = apply {
            if !p.art.is_empty() {
                self.float_art(p.art, p.anchor)
            } else {
                self.drawing = Default::default();
                self.block_editor.plan = Some(p);
                self.begin_block(Action::Smart {
                    sheet: draft.target.sheet,
                });
            }
        } else {
            self.block_editor.dialog = Some(draft)
        }
    }
}
