use super::*;
fn field(key: &str, i: usize) -> SymbolField {
    SymbolField {
        id: Id::new_v4(),
        key: key.into(),
        name: key.into(),
        value: String::new(),
        font: Default::default(),
        hidden: false,
        show_name: false,
        locked: false,
        offset: Point::new(720_000, (i as i64 + 1) * 1_000_000),
        rotation: 0,
        horizontal: TextAnchor::Start,
        vertical: TextAnchor::Center,
        automatic: false,
        auto_orientation: None,
    }
}
fn mm(ui: &mut egui::Ui, x: &mut i64) {
    let mut v = *x as f64 * 0.00000254;
    if ui
        .add(
            egui::DragValue::new(&mut v)
                .range(-5000.0..=5000.0)
                .speed(0.1)
                .max_decimals(8)
                .suffix(" mm"),
        )
        .changed()
    {
        *x = (v / 0.00000254).round() as i64
    }
}
fn group(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::CollapsingHeader::new(egui::RichText::new(title).strong())
        .default_open(true)
        .show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(5.)
                .fill(ui.visuals().faint_bg_color)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    body(ui);
                });
        });
}
impl Editor {
    pub(in super::super) fn pending(&self) -> bool {
        self.draft.as_ref().is_some_and(|(a, b)| a != b)
    }
    fn parameters(&mut self, ui: &mut egui::Ui, p: &mut ParameterSet) {
        ui.horizontal_wrapped(|ui| {
            for (i, name) in ["All", "Parameters", "Rules", "Classes"].iter().enumerate() {
                ui.selectable_value(&mut self.filter, i as u8, *name);
            }
        });
        let search = self.search.to_lowercase();
        let mut remove = None;
        let mut move_to = None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.strong("Name");
                ui.add_space(38.);
                ui.strong("Value");
            });
            ui.separator();
            let count = p.fields.len();
            let mut visible = false;
            for (i, f) in p.fields.iter_mut().enumerate() {
                let class = matches!(f.key.as_str(), "Net Class" | "Netclass" | "Component Class");
                if self.filter != 0 && self.filter != if class { 3 } else { 1 }
                    || !format!("{} {}", f.name, f.value)
                        .to_lowercase()
                        .contains(&search)
                {
                    continue;
                }
                visible = true;
                ui.push_id(f.id, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui.selectable_label(self.row == Some(i), &f.name).clicked() {
                            self.row = Some(i)
                        }
                        let text = ui.add_enabled(
                            !f.locked,
                            egui::TextEdit::singleline(&mut f.value)
                                .desired_width(ui.available_width().max(65.) - 5.),
                        );
                        if text.has_focus() {
                            self.row = Some(i)
                        }
                        if self.row == Some(i) && self.focus {
                            text.request_focus();
                            self.focus = false
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        let mut shown = !f.hidden;
                        if ui
                            .add_enabled(!f.locked, egui::Checkbox::new(&mut shown, "Visible"))
                            .changed()
                        {
                            f.hidden = !shown
                        }
                        component_lock(ui, &mut f.locked, "parameter");
                        if ui
                            .add_enabled(!f.locked && i > 0, egui::Button::new("Up"))
                            .clicked()
                        {
                            move_to = Some((i, i - 1))
                        }
                        if ui
                            .add_enabled(!f.locked && i + 1 < count, egui::Button::new("Down"))
                            .clicked()
                        {
                            move_to = Some((i, i + 1))
                        }
                        if ui
                            .add_enabled(!f.locked, egui::Button::new("Delete"))
                            .clicked()
                        {
                            remove = Some(i)
                        }
                    });
                });
            }
            if !visible {
                ui.vertical_centered(|ui| {
                    for (i, line) in ["No Parameters", "No Rules", "No Classes"]
                        .iter()
                        .enumerate()
                    {
                        if self.filter == 0 || self.filter == i as u8 + 1 {
                            ui.weak(*line);
                        }
                    }
                });
            }
            if let Some(i) = remove {
                p.fields.remove(i);
                self.row = None
            }
            if let Some((i, j)) = move_to {
                p.fields.swap(i, j);
                self.row = Some(j)
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.menu_button("Add…", |ui| {
                    ui.menu_button("Class", |ui| {
                        for key in ["Net Class", "Component Class"] {
                            if ui.button(key).clicked() {
                                let i = p.fields.len();
                                p.fields.push(field(key, i));
                                self.search.clear();
                                self.filter = 0;
                                self.row = Some(i);
                                self.focus = true;
                                ui.close();
                            }
                        }
                    });
                });
                if ui
                    .add_enabled(self.row.is_some(), egui::Button::new("Edit"))
                    .clicked()
                {
                    self.focus = true
                }
            });
        });
    }
    fn show(&mut self, ui: &mut egui::Ui, d: &mut Directive, locked: bool) {
        let title = d.name();
        ui.horizontal_wrapped(|ui| {
            ui.strong(title);
            ui.separator();
            ui.weak("Directives");
            component_lock(ui, &mut d.locked, title);
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Search")
                .desired_width(f32::INFINITY),
        );
        if let Some(src) = &d.source {
            ui.small(format!("KiCad · {src}"));
        }
        ui.add_enabled_ui(!locked, |ui| self.settings(ui, d));
    }

    fn settings(&mut self, ui: &mut egui::Ui, d: &mut Directive) {
        match &mut d.kind {
            Kind::Set(p) => {
                group(ui, "Location", |ui| {
                    if p.style == Marker::Label {
                        ui.label("Location follows the electrical label.");
                        return;
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label("(X/Y)");
                        let origin = p.position;
                        mm(ui, &mut p.position.x);
                        mm(ui, &mut p.position.y);
                        if p.position != origin {
                            p.target = None
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Rotation");
                        let mut angle = p.rotation;
                        egui::ComboBox::from_id_salt("direction")
                            .selected_text(format!("{angle} Degrees"))
                            .show_ui(ui, |ui| {
                                for a in [0, 90, 180, 270] {
                                    ui.selectable_value(&mut angle, a, format!("{a} Degrees"));
                                }
                            });
                        if angle != p.rotation {
                            engine::orient(p, (angle + 360 - p.rotation) % 360, false)
                        }
                    });
                });
                group(ui, "Properties", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Label");
                        ui.add(
                            egui::TextEdit::singleline(&mut p.caption)
                                .desired_width((ui.available_width() - 6.).max(72.)),
                        );
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Style");
                        if p.style != Marker::Label {
                            egui::ComboBox::from_id_salt("style")
                                .selected_text(format!("{:?}", p.style))
                                .show_ui(ui, |ui| {
                                    for k in [
                                        Marker::Large,
                                        Marker::Small,
                                        Marker::Diamond,
                                        Marker::Round,
                                        Marker::Rectangle,
                                        Marker::Dot,
                                    ] {
                                        ui.selectable_value(&mut p.style, k, format!("{k:?}"));
                                    }
                                });
                        }
                        ui.color_edit_button_srgb(&mut d.color);
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut p.hidden, "Hide label");
                        ui.label("Length");
                        mm(ui, &mut p.length);
                    });
                });
                group(ui, "Parameters", |ui| self.parameters(ui, p));
            }
            Kind::Blanket(b) => {
                group(ui, "Properties", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Border Width");
                        ui.add(
                            egui::DragValue::new(&mut b.width_um)
                                .range(1..=100000)
                                .suffix(" µm"),
                        );
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Line Style");
                        let options = [
                            (PenStyle::Solid, "Solid"),
                            (PenStyle::Dash, "Dashed"),
                            (PenStyle::Dot, "Dotted"),
                            (PenStyle::DashDot, "Dash Dot"),
                            (PenStyle::DashDotDot, "Dash Dot Dot"),
                        ];
                        egui::ComboBox::from_id_salt("line")
                            .selected_text(
                                options
                                    .iter()
                                    .find(|(pen, _)| *pen == b.style.pen)
                                    .unwrap()
                                    .1,
                            )
                            .show_ui(ui, |ui| {
                                for (pen, name) in options {
                                    ui.selectable_value(&mut b.style.pen, pen, name);
                                }
                            });
                    });
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut b.style.border, "Border Color");
                        ui.color_edit_button_srgb(&mut d.color);
                    });
                    ui.horizontal_wrapped(|ui| {
                        let mut enabled = b.style.fill.is_some();
                        if ui.checkbox(&mut enabled, "Fill Color").changed() {
                            b.style.fill = enabled.then_some(GraphicFill {
                                style: FillStyle::Solid,
                                color: [255; 3],
                                alpha: 75,
                            });
                        }
                        if let Some(fill) = &mut b.style.fill {
                            ui.color_edit_button_srgb(&mut fill.color);
                            ui.add(
                                egui::DragValue::new(&mut fill.alpha)
                                    .range(0..=255)
                                    .prefix("α "),
                            );
                        }
                    });
                    ui.separator();
                    ui.checkbox(&mut b.collapsed, "Collapsed and Disabled");
                });
                if d.source.is_some() {
                    group(ui, "KiCad rule area", |ui| {
                        ui.label("Crossing nets and partially enclosed components");
                        ui.checkbox(&mut b.exclude.bom, "Exclude from BOM");
                        ui.checkbox(&mut b.exclude.board, "Exclude from PCB");
                        ui.checkbox(&mut b.exclude.dnp, "Not fitted");
                        ui.checkbox(&mut b.exclude.simulation, "Exclude from simulation");
                    });
                } else {
                    ui.small("Applies to endpoints, enclosed segments, identifiers and fully enclosed parts.");
                }
            }
        }
    }
}
impl DesktopApp {
    pub(in super::super) fn directive_properties(&mut self, ui: &mut egui::Ui) -> bool {
        if self.block_editor.busy() {
            return false;
        }
        let placing = matches!(self.tool, Tool::ParameterSet | Tool::Blanket);
        let Some(s) = self.state.as_ref() else {
            return false;
        };
        let current = if placing {
            self.directive.placement.clone()
        } else if self.tool == Tool::Select {
            s.schematic
                .sheets
                .iter()
                .flat_map(|p| &p.directives)
                .find(|d| self.selection.single() == Some(d.id))
                .cloned()
        } else {
            None
        };
        let target = self.drawing_target();
        let e = &mut self.directive;
        if !placing
            && e.pending()
            && e.draft
                .as_ref()
                .is_some_and(|(old, _)| Some(old) != current.as_ref() || target != e.owner)
        {
            ui.colored_label(Color32::ORANGE,"Directive or selection changed. Return to the original selection or discard the draft.");
            if ui.button("Discard draft").clicked() {
                e.draft = None
            }
            return true;
        }
        let Some(original) = current else {
            return false;
        };
        if placing && !self.placement_paused {
            ui.heading(original.name());
            ui.label("Tab pauses placement for Properties.");
            return true;
        }
        if !placing
            && (target != e.owner || e.draft.as_ref().is_none_or(|(old, _)| old != &original))
        {
            e.draft = Some((original.clone(), original.clone()));
            e.owner = target;
            e.row = None;
            e.search.clear();
        }
        let mut d = if placing {
            original.clone()
        } else {
            e.draft.as_ref().unwrap().1.clone()
        };
        ui.push_id(("directive", original.id), |ui| {
            e.show(ui, &mut d, !placing && original.locked)
        });
        if placing {
            e.placement = Some(d);
            ui.horizontal(|ui| {
                if ui.button("Resume").clicked() {
                    ui.memory_mut(|m| m.stop_text_input());
                    self.resume_interaction()
                }
                if ui.button("Cancel").clicked() {
                    self.bar_tool(Tool::Select)
                }
            });
        } else {
            let mut full = s.clone();
            if let Some(all) = &self.documents.full_schematic {
                full.schematic.clone_from(all)
            }
            let membership = engine::analyze(&full);
            let mut received = false;
            let sheet = full
                .schematic
                .sheets
                .iter()
                .find(|x| x.id == d.sheet_id)
                .map(|x| x.name.clone())
                .unwrap_or_default();
            for (id, path) in std::iter::once((d.id, sheet)).chain(
                eda_engine::channels::views(&full.schematic, d.sheet_id)
                    .into_iter()
                    .map(|(instance, path)| (eda_engine::channels::scoped(instance, d.id), path)),
            ) {
                if let Some(scope) = membership.scopes.get(&id) {
                    if !received {
                        ui.strong("Effective members");
                        received = true
                    }
                    ui.weak(format!("Sheet · {path}"));
                    if let Kind::Set(p) = &d.kind {
                        for f in &p.fields {
                            if let Some(value) = scope.fields.get(&f.id)
                                && f.value.contains("${")
                            {
                                ui.label(format!("{} · {value}", f.name));
                            }
                        }
                    }
                    for (what, items) in [("Nets", &scope.nets), ("Components", &scope.parts)] {
                        ui.label(format!(
                            "{what} · {}",
                            items.iter().cloned().collect::<Vec<_>>().join(", ")
                        ));
                    }
                    if let Some(message) = &scope.warning {
                        ui.colored_label(Color32::ORANGE, message);
                    }
                }
            }
            if let Some(x) = engine::check_target(s, &d).err() {
                ui.colored_label(Color32::ORANGE, x.to_string());
            }
            if original.locked && !d.locked {
                ui.colored_label(Color32::ORANGE, "Confirm unlock to allow editing.");
            }
            let mut apply = false;
            let mut cancel = false;
            ui.horizontal(|ui| {
                apply = ui
                    .add_enabled(
                        d != original,
                        egui::Button::new(if original.locked {
                            "Confirm unlock"
                        } else {
                            "Apply"
                        }),
                    )
                    .clicked();
                cancel = ui.button("Cancel").clicked();
            });
            e.draft = (!cancel).then_some((original, d.clone()));
            if apply {
                ui.memory_mut(|m| m.stop_text_input());
                self.commit_directive(&s.clone(), d)
            }
        }
        true
    }
}
