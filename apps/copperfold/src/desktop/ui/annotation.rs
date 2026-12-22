use super::*;
use crate::desktop::surface;
use eda_engine::annotation::Review;

pub(super) struct Draft {
    request: Review,
    revision: ProjectRevision,
    listed: bool,
    eco: bool,
    valid: bool,
    message: String,
}

impl DesktopApp {
    pub(super) fn open_annotation(&mut self) {
        let (Some(s), Some(revision)) = (&self.state, self.revision) else {
            return;
        };
        let sch = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&s.schematic);
        self.annotate = Some(Draft {
            request: Review {
                starts: sch.sheets.iter().map(|p| (p.id, 1)).collect(),
                ..Default::default()
            },
            revision,
            listed: false,
            eco: false,
            valid: false,
            message: String::new(),
        });
    }
    pub(super) fn annotation_dialog(&mut self, ctx: &egui::Context) {
        let (Some(mut d), Some(mut s)) = (self.annotate.take(), self.state.clone()) else {
            return;
        };
        if let Some(sch) = &self.documents.full_schematic {
            s.schematic.clone_from(sch);
        }
        let mut execute = false;
        let dialog = surface::dialog(ctx, "annotate_schematic").show(ctx, |ui| {
            surface::title(
                ui,
                if d.eco {
                    "Engineering Change Order"
                } else {
                    "Annotate Schematics"
                },
                surface::Size::Review,
            );
            if Some(d.revision) != self.revision {
                ui.label("Project changed. Close and regenerate the changes list.");
                if ui.button("Close").clicked() {
                    ui.close();
                }
                return;
            }
            let req = &mut d.request;
            let old = req.clone();
            if !d.eco {
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(
                        &mut req.numbering.renumber,
                        "Reset all unlocked designators",
                    );
                    ui.add_enabled_ui(!req.numbering.renumber, |ui| {
                        ui.checkbox(&mut req.duplicates, "Reset duplicate designators")
                    });
                    let mut selected = req.selected.is_some();
                    if ui
                        .checkbox(&mut selected, "Selected components only")
                        .changed()
                    {
                        req.selected =
                            selected.then(|| self.selection.ids.iter().copied().collect());
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    let mut order = (req.numbering.columns_first, req.upward);
                    egui::ComboBox::from_label("Order")
                        .selected_text(order_name(order))
                        .show_ui(ui, |ui| {
                            for key in [(true, false), (true, true), (false, false), (false, true)]
                            {
                                ui.selectable_value(&mut order, key, order_name(key));
                            }
                        });
                    (req.numbering.columns_first, req.upward) = order;
                    ui.selectable_value(&mut req.designator, false, "Part center");
                    ui.selectable_value(&mut req.designator, true, "Designator");
                });
                egui::ScrollArea::vertical()
                    .id_salt("sheets")
                    .max_height(95.)
                    .show(ui, |ui| {
                        for page in &s.schematic.sheets {
                            ui.push_id(page.id, |ui| {
                                ui.horizontal(|ui| {
                                    let mut on = req.starts.contains_key(&page.id);
                                    ui.checkbox(&mut on, &page.name);
                                    if on {
                                        ui.label("Start at");
                                        ui.add(
                                            egui::DragValue::new(
                                                req.starts.entry(page.id).or_insert(1),
                                            )
                                            .range(1..=u32::MAX),
                                        );
                                    } else {
                                        req.starts.remove(&page.id);
                                    }
                                })
                            });
                        }
                    });
                if s.schematic
                    .components
                    .iter()
                    .any(|c| c.package_id.is_some())
                {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Complete Existing Packages");
                        let mut mode = if !req.pack {
                            0
                        } else if req.per_sheet {
                            1
                        } else {
                            2
                        };
                        for (i, label) in ["None", "Per Sheet", "Whole Project"]
                            .into_iter()
                            .enumerate()
                        {
                            ui.selectable_value(&mut mode, i, label);
                        }
                        req.pack = mode != 0;
                        req.per_sheet = mode == 1;
                        ui.checkbox(&mut req.replace, "Replace Sub-Parts");
                        ui.checkbox(&mut req.strict, "Require matching PartId");
                    });
                }
            }
            let eligible = req.eligible(&s);
            if !d.eco {
                req.locks.retain(|id, _| {
                    s.schematic
                        .components
                        .iter()
                        .any(|c| c.id == *id && eligible.contains(&c.physical_id()))
                });
                ui.horizontal_wrapped(|ui| {
                    for (name, lock, part) in [
                        ("Lock references", true, false),
                        ("Unlock references", false, false),
                        ("Lock parts", true, true),
                        ("Unlock parts", false, true),
                    ] {
                        if ui.button(name).clicked() {
                            for c in s
                                .schematic
                                .components
                                .iter()
                                .filter(|c| eligible.contains(&c.physical_id()))
                            {
                                let entry = req.locks.entry(c.id).or_insert((
                                    c.part_options.lock_designator,
                                    c.part_options.lock_part,
                                ));
                                if !part {
                                    entry.0 = lock;
                                } else if c.package_id.is_some() {
                                    entry.1 = lock;
                                }
                            }
                        }
                    }
                });
            }
            let preview = d.listed.then(|| req.preview(&s));
            let mut changes = 0;
            if let Some(Err(e)) = &preview {
                ui.colored_label(Color32::DARK_RED, e.to_string());
            }
            let after = preview.as_ref().and_then(|r| r.as_ref().ok());
            let nets = if req.pack && after.is_some() {
                eda_engine::connectivity::compile(&s)
            } else {
                vec![]
            };
            egui::ScrollArea::both()
                .id_salt("rows")
                .max_height(285.)
                .show(ui, |ui| {
                    egui::Grid::new("changes").striped(true).show(ui, |ui| {
                        for name in [
                            "Sheet",
                            "Current",
                            "Proposed",
                            "Ref lock",
                            "Part lock",
                            "XY mm",
                            "Effects",
                        ] {
                            ui.strong(name);
                        }
                        ui.end_row();
                        for c in &s.schematic.components {
                            let editable = eligible.contains(&c.physical_id());
                            let proposed = after.and_then(|state| {
                                state.schematic.components.iter().find(|p| p.id == c.id)
                            });
                            let name = |c: &eda_model::Component| {
                                s.symbols
                                    .symbols
                                    .iter()
                                    .find(|v| v.id == c.symbol_id)
                                    .map_or_else(
                                        || c.designator.clone(),
                                        |v| {
                                            v.shown_designator(
                                                &c.designator,
                                                self.preferences.numeric_unit_suffix,
                                            )
                                        },
                                    )
                            };
                            let sheet = s
                                .schematic
                                .sheets
                                .iter()
                                .find(|p| p.id == c.sheet_id)
                                .map_or("?", |p| &p.name);
                            ui.label(sheet);
                            ui.label(name(c));
                            let changed = proposed.is_some_and(|p| p != c);
                            if changed {
                                changes += 1;
                            }
                            ui.label(proposed.map_or_else(|| "—".into(), name));
                            let mut locks = req.locks.get(&c.id).copied().unwrap_or((
                                c.part_options.lock_designator,
                                c.part_options.lock_part,
                            ));
                            let initial = locks;
                            ui.add_enabled(
                                editable && !d.eco,
                                egui::Checkbox::without_text(&mut locks.0),
                            );
                            ui.add_enabled(
                                editable && !d.eco && c.package_id.is_some(),
                                egui::Checkbox::without_text(&mut locks.1),
                            );
                            if initial != locks {
                                for sibling in s
                                    .schematic
                                    .components
                                    .iter()
                                    .filter(|p| p.physical_id() == c.physical_id())
                                {
                                    req.locks
                                        .entry(sibling.id)
                                        .or_insert((locks.0, sibling.part_options.lock_part))
                                        .0 = locks.0;
                                }
                                req.locks.insert(c.id, locks);
                            }
                            let (x, y) = req.reference(&s, c);
                            ui.label(format!(
                                "{:.2}, {:.2}",
                                x as f32 / NATIVE_PER_MM,
                                y as f32 / NATIVE_PER_MM
                            ));
                            if !editable {
                                ui.label("Excluded or locked sibling");
                            } else if let Some(p) =
                                proposed.filter(|p| p.package_id != c.package_id)
                            {
                                ui.vertical(|ui| {
                                    ui.label(format!(
                                        "Package {} → {}",
                                        c.physical_id(),
                                        p.physical_id()
                                    ));
                                    if let Some(sym) =
                                        s.symbols.symbols.iter().find(|v| v.id == c.symbol_id)
                                        && let Some(dest) =
                                            s.symbols.symbols.iter().find(|v| v.id == p.symbol_id)
                                    {
                                        for pin in &sym.pins {
                                            let net = nets
                                                .iter()
                                                .find(|n| {
                                                    n.pins.iter().any(|v| {
                                                        v.component_id == c.id
                                                            && v.symbol_pin_id == pin.id
                                                    })
                                                })
                                                .and_then(|n| n.names.first())
                                                .map_or("unnamed", String::as_str);
                                            let to = dest
                                                .pins
                                                .iter()
                                                .find(|q| q.position == pin.position)
                                                .map_or("disconnect", |q| &q.number);
                                            ui.label(format!("{net} · {} → {to}", pin.number));
                                        }
                                    }
                                });
                            } else {
                                ui.label(if changed { "Change" } else { "" });
                            }
                            ui.end_row();
                        }
                    });
                });
            if old != *req {
                d.listed = false;
                d.valid = false;
                d.message.clear();
            }
            ui.label(&d.message);
            ui.horizontal(|ui| {
                if d.eco {
                    if ui.button("Validate").clicked() {
                        match req.validate(&s) {
                            Ok(()) => {
                                d.valid = true;
                                d.message = format!("{changes} validated changes");
                            }
                            Err(e) => {
                                d.valid = false;
                                d.message = e.to_string();
                            }
                        }
                    }
                    if ui
                        .add_enabled(d.valid, egui::Button::new("Execute"))
                        .clicked()
                    {
                        execute = true;
                        ui.close();
                    }
                    if ui.button("Back").clicked() {
                        d.eco = false;
                        d.valid = false;
                    }
                } else {
                    if ui.button("Update Changes List").clicked() {
                        d.listed = true;
                        d.message.clear();
                    }
                    if ui
                        .add_enabled(
                            d.listed && changes > 0,
                            egui::Button::new("Accept Changes (Create ECO)"),
                        )
                        .clicked()
                    {
                        d.eco = true;
                    }
                }
                if ui.button("Close").clicked() {
                    ui.close();
                }
            });
        });
        if execute {
            self.execute(Command::ReviewAnnotation {
                review: Box::new(d.request),
            });
        } else if !dialog.should_close() {
            self.annotate = Some(d);
        }
    }
}
fn order_name(order: (bool, bool)) -> &'static str {
    match order {
        (true, false) => "Down Then Across",
        (true, true) => "Up Then Across",
        (false, false) => "Across Then Down",
        (false, true) => "Across Then Up",
    }
}
