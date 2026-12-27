use super::*;

pub(super) fn placement_valid(item: &Item) -> bool {
    match item {
        Item::Figure(f) => {
            (0.0001..=100.).contains(&f.width_mm()) && f.corner_radius.is_none_or(|r| r > 0)
        }
        _ => item.valid(),
    }
}
pub(super) fn number(ui: &mut egui::Ui, label: &str, x: &mut i64, divisor: f64) -> bool {
    let mut mm = *x as f64 * 0.00000254 / divisor;
    ui.label(label);
    let changed = ui
        .add(
            egui::DragValue::new(&mut mm)
                .speed(0.1)
                .max_decimals(6)
                .update_while_editing(false)
                .suffix(" mm"),
        )
        .changed();
    if changed {
        *x = (mm * divisor / 0.00000254).round() as i64;
    }
    ui.end_row();
    changed
}
pub(super) fn axis(
    ui: &mut egui::Ui,
    name: &str,
    dimension: &str,
    a: &mut i64,
    b: &mut i64,
    kind: DrawingKind,
) {
    if kind == Line {
        number(ui, &format!("{name}1"), a, 1.);
        number(ui, &format!("{name}2"), b, 1.);
        return;
    }
    let ellipse = kind == Ellipse;
    let mut length = b.saturating_sub(*a).saturating_abs();
    let mut x = if ellipse {
        a.midpoint(*b)
    } else {
        (*a).min(*b)
    };
    let moved = number(ui, name, &mut x, 1.);
    let sized = number(ui, dimension, &mut length, if ellipse { 2. } else { 1. });
    if moved || sized {
        length = length.max(0);
        let left = if ellipse {
            x.saturating_sub(length / 2)
        } else {
            x
        };
        let right = left.checked_add(length).unwrap_or(left);
        (*a, *b) = if *a <= *b {
            (left, right)
        } else {
            (right, left)
        };
    }
}
fn fields(panel: &mut panel::Panel, ui: &mut egui::Ui, item: &mut Item, placing: bool, s: &Sheet) {
    ui.strong(item.name());
    ui.separator();
    match item {
        Item::Figure(f) => panel.fields(ui, f, placing),
        Item::Text(t) => {
            if !placing && let Some(d) = &mut t.sheet {
                ui.checkbox(&mut d.locked, "Locked");
            }
            ui.add_enabled_ui(!t.locked(), |ui| {
                if !placing {
                    ui.strong("Location");
                    egui::Grid::new("string location").show(ui, |ui| {
                        number(ui, "X", &mut t.position.x, 1.);
                        number(ui, "Y", &mut t.position.y, 1.);
                        let table = t.table().is_some();
                        if let Some(f) = t.sheet.as_mut().and_then(|d| d.frame.as_mut()) {
                            if table {
                                for (name, n) in [("Width", f.size().x), ("Height", f.size().y)] {
                                    ui.label(name);
                                    ui.label(format!("{:.4} mm", n as f64 * 0.00000254));
                                    ui.end_row();
                                }
                            } else {
                                let mut size = f.size();
                                if number(ui, "Width", &mut size.x, 1.)
                                    | number(ui, "Height", &mut size.y, 1.)
                                {
                                    f.outline.end = if f.turn.is_multiple_of(180) {
                                        size
                                    } else {
                                        Point::new(size.y, size.x)
                                    };
                                }
                            }
                        }
                    });
                }
                if let Some(f) = t.frame() {
                    ui.weak(format!(
                        "Frame {}°{}",
                        f.turn,
                        if f.reflected { " · reflected" } else { "" }
                    ));
                }
                let display =
                    eda_engine::sheet_text::evaluate(t, eda_engine::sheet_text::variables(s));
                let (index, active) =
                    if let Some(table) = t.sheet.as_mut().and_then(|d| d.table.as_mut()) {
                        let owners = table.owners().unwrap();
                        let i = panel.cell.min(owners.len() - 1);
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Cell");
                            egui::ComboBox::from_id_salt("active cell")
                                .selected_text(table.address(i))
                                .show_ui(ui, |ui| {
                                    for (j, &owner) in owners.iter().enumerate() {
                                        let mut name = table.address(j);
                                        if j != owner {
                                            name.push_str(&format!(" → {}", table.address(owner)));
                                        }
                                        ui.selectable_value(&mut panel.cell, j, name);
                                    }
                                });
                        });
                        let owner = owners[panel.cell];
                        let [dx, dy] = table.cells[owner].span;
                        ui.label(format!("Editing {} · {dx} × {dy}", table.address(owner)));
                        (owner, &mut table.cells[owner].text)
                    } else {
                        (0, t)
                    };
                ui.push_id(index, |ui| {
                    ui.strong("Text");
                    string_edit(ui, active);
                    if display.values[index] != active.value {
                        ui.label(format!("Display · {}", display.values[index]));
                    }
                    for warning in display.warnings.iter().take(5) {
                        ui.colored_label(Color32::LIGHT_RED, warning);
                    }

                    if let Some(f) = active.sheet.as_mut().and_then(|d| d.frame.as_mut()) {
                        let mut margin = f.margins[0];
                        if f.margins != [margin; 4] {
                            ui.colored_label(
                                Color32::YELLOW,
                                format!(
                                    "L/T/R/B {:?} mm · changing Text Margin replaces all four.",
                                    f.margins.map(|n| (n as f64 * 0.00254).round() / 1000.)
                                ),
                            );
                        }
                        egui::Grid::new("inset").show(ui, |ui| {
                            if number(ui, "Text Margin", &mut margin, 1.) {
                                f.margins = [margin; 4];
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(&mut f.wrap, "Word Wrap");
                            ui.add_enabled(
                                !f.wrap,
                                egui::Checkbox::new(&mut f.clip, "Clip to Area"),
                            );
                            if f.wrap {
                                ui.checkbox(&mut f.spill_vertical, "Allow vertical overflow");
                            }
                        });
                        ui.collapsing("Border and Fill", |ui| {
                            panel::appearance(ui, &mut f.outline)
                        });
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Text rotation");
                        for angle in [0, 90, 180, 270] {
                            ui.selectable_value(&mut active.rotation, angle, format!("{angle}°"));
                        }
                    });
                    egui::Grid::new("string size").show(ui, |ui| {
                        number(ui, "Text Height", &mut active.height, 1.);
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut active.bold, "Bold");
                        ui.checkbox(&mut active.italic, "Italic");
                    });
                    if let Some(d) = &mut active.sheet {
                        if let Some(face) = &d.face {
                            ui.label(format!("{face} · Ubuntu substitute"));
                        }
                        let mut url = d.hyperlink.clone().unwrap_or_default();
                        ui.label("URL");
                        if ui.text_edit_singleline(&mut url).changed() {
                            d.hyperlink = (!url.is_empty()).then_some(url)
                        }
                        ui.horizontal_wrapped(|ui| {
                            let mut color = d.color.unwrap_or([0, 0, 194]);
                            if ui.color_edit_button_srgb(&mut color).changed() {
                                d.color = Some(color);
                            }
                            ui.checkbox(&mut d.hidden, "Hidden");
                        });
                        panel::opacity(ui, &mut d.alpha);
                        if d.kicad {
                            ui.label(if d.excluded_from_sim {
                                "Excluded from source simulation"
                            } else {
                                "Inert text · simulation disabled"
                            });
                        }
                    }
                    ui.strong("Justification");
                    for (names, a) in [
                        (["Left", "Center", "Right"], &mut active.horizontal),
                        (["Top", "Middle", "Bottom"], &mut active.vertical),
                    ] {
                        ui.horizontal_wrapped(|ui| {
                            for (name, value) in names.into_iter().zip([
                                TextAnchor::Start,
                                TextAnchor::Center,
                                TextAnchor::End,
                            ]) {
                                ui.selectable_value(a, value, name);
                            }
                        });
                    }
                });
            });
        }
    }
}
fn multiline<'a>(ui: &egui::Ui, text: &'a mut String) -> egui::TextEdit<'a> {
    let modifiers = ui.input(|i| i.modifiers);
    egui::TextEdit::multiline(text)
        .return_key(egui::KeyboardShortcut::new(modifiers, egui::Key::Enter))
}
fn string_edit(ui: &mut egui::Ui, t: &mut SymbolText) {
    let field = if t.frame().is_some() || t.value.contains('\n') {
        multiline(ui, &mut t.value).desired_rows(3)
    } else {
        egui::TextEdit::singleline(&mut t.value)
    };
    ui.add_enabled(
        t.spans.is_empty(),
        field.desired_width(ui.available_width()),
    );
    if !t.spans.is_empty() {
        ui.weak("Imported formatted text · clear formatting before changing the string.");
        if ui.button("Clear spans").clicked() {
            t.spans.clear();
        }
    }
}
impl DesktopApp {
    pub(in super::super) fn drawing_properties(&mut self, ui: &mut egui::Ui) -> bool {
        if !self.check_drawing() || self.drawing.target.is_none() {
            return false;
        }
        let Some(mut s) = self.page().cloned() else {
            return false;
        };
        // The dock already owns scrolling. Its viewport height would otherwise
        // clamp nested rows at the bottom and overlap the action buttons.
        ui.set_max_height(f32::INFINITY);
        let mut e = std::mem::take(&mut self.drawing);
        if let Some(g) = &mut e.gesture {
            if matches!(g.mode, Mode::Place { .. }) {
                ui.add_enabled_ui(e.paused, |ui| {
                    fields(&mut e.panel, ui, &mut g.items[0], true, &s)
                });
                if e.paused {
                    let valid = placement_valid(&g.items[0]);
                    if !valid {
                        ui.colored_label(
                            Color32::LIGHT_RED,
                            "Check text, positive height or stroke (0.0001–100 mm).",
                        );
                    }
                    if ui.add_enabled(valid, egui::Button::new("Resume")).clicked() {
                        e.paused = false;
                        self.status = "Click or Enter to place".into();
                    }
                } else if ui.button("Pause to edit    Tab").clicked() {
                    e.paused = true;
                }
            } else {
                ui.strong(format!("{} drawing objects", g.items.len()));
            }
            if ui.button("Cancel").clicked() {
                e = Editor::default();
            }
        } else if e.inline.is_some() {
            ui.strong("Editing text · click the green check to apply · Escape cancels");
        } else if let (Some(item), [k]) = (&mut e.draft, e.selected.as_slice()) {
            let k = *k;
            ui.push_id((s.id, k), |ui| fields(&mut e.panel, ui, item, false, &s));
            if !item.valid() || !e.panel.valid() {
                ui.colored_label(
                    Color32::LIGHT_RED,
                    "Check text, height, endpoints, dimensions and stroke (0.0001–100 mm).",
                );
            }
            let changed = *item != k.read(&s);
            if ui
                .add_enabled(
                    changed && item.valid() && e.panel.valid(),
                    egui::Button::new("Apply"),
                )
                .clicked()
            {
                item.put(&mut s, Some(k));
                self.commit_drawing(&mut e, &s);
            } else if ui.button("Cancel").clicked() {
                e = Editor::default();
            } else if matches!(item, Item::Figure(_))
                && ui
                    .add_enabled(!changed, egui::Button::new("Redraw"))
                    .clicked()
            {
                let item = item.clone();
                self.drawing = e;
                self.start_drawing(item, true);
                return true;
            }
        } else {
            ui.strong("Sheet text and drawings");
            ui.label("Drag a selected object to move the group.");
        }
        if e.selected() {
            ui.separator();
            ui.weak(format!("{} selected", e.selected.len()));
        }
        self.drawing = e;
        true
    }
    pub(in super::super) fn drawing_controls(&mut self, ui: &mut egui::Ui, s: &Sheet) {
        if s.notes.is_empty() && s.graphics.is_empty() {
            return;
        }
        ui.collapsing("Sheet text and drawings", |ui| {
            let revision = self.revision.map(|r| (r.session_id, r.sequence));
            for k in keys(s, self.sch_filter) {
                ui.push_id((s.id, revision, k), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let item = k.read(s);
                        let redraw = matches!(item, Item::Figure(_));
                        let edit = ui.button("Edit").clicked();
                        let place = redraw && ui.button("Redraw").clicked();
                        let delete = ui.button("Delete").clicked();
                        if (edit || place || delete) && self.page().is_some_and(|p| s == p) {
                            self.select_drawings(s, vec![k]);
                            if place {
                                self.start_drawing(item.clone(), true);
                            }
                            if delete {
                                self.delete_drawings(ui.ctx());
                            }
                        }
                        ui.label(match item {
                            Item::Text(t) if t.table().is_some() => "Table".into(),
                            Item::Text(t) if t.frame().is_some() => {
                                format!("Text Frame · {}", t.value)
                            }
                            Item::Text(t) => t.value,
                            Item::Figure(g) => kind_name(g.kind).to_owned(),
                        });
                    })
                });
            }
        });
    }
    pub(in super::super) fn inline_string(
        &mut self,
        ui: &mut egui::Ui,
        v: &View,
        s: &Sheet,
        canvas: &egui::Response,
    ) {
        use egui::text::{CCursor, CCursorRange};
        let Some(first) = self.drawing.inline else {
            return;
        };
        let mut e = std::mem::take(&mut self.drawing);
        let (Some(Item::Text(t)), [k]) = (&mut e.draft, e.selected.as_slice()) else {
            return;
        };
        if !t.spans.is_empty() {
            self.status =
                "Imported formatted text · clear spans in Properties before editing".into();
            e.inline = None;
            self.drawing = e;
            self.reveal(PanelTab::Properties);
            return;
        }
        let id = egui::Id::unique((
            "inline sheet text",
            s.id,
            self.revision.map(|r| r.sequence),
            *k,
        ));
        let bounds = text_rect(
            ui.painter(),
            v,
            s,
            &s.notes[match *k {
                Key::Text(i) => i,
                _ => unreachable!(),
            }],
        );
        let frame = t.frame().is_some();
        // Reserve room below the floating Active Bar, even when the frame
        // is partially outside the viewport or the Properties dock opens.
        let top = v.rect.min + Vec2::Y * 48.;
        let available = (v.rect.max - top - Vec2::new(56., 4.)).max(Vec2::splat(24.));
        let size = if frame {
            bounds.size().max(Vec2::new(160., 60.))
        } else {
            Vec2::new(205., 24.)
        }
        .min(available);
        let at = bounds
            .min
            .clamp(top, (v.rect.max - size - Vec2::new(54., 0.)).max(top));
        let area = Rect::from_min_size(at, size);
        let buttons = Rect::from_min_size(area.right_top(), Vec2::new(52., 24.));
        let button = |ui: &mut egui::Ui, x: f32, apply: bool, color| {
            let r = Rect::from_min_size(buttons.min + Vec2::new(x, 0.), Vec2::splat(24.));
            let response = ui
                .put(r, egui::Button::new("").fill(color))
                .on_hover_text(if apply { "Apply" } else { "Cancel" });
            let c = response.rect.center();
            let line = Stroke::new(2.2, Color32::WHITE);
            let point = |x, y| c + Vec2::new(x, y);
            if apply {
                ui.painter().add(egui::Shape::line(
                    vec![point(-6., 0.), point(-2., 5.), point(6., -5.)],
                    line,
                ));
            } else {
                for dir in [-5., 5.] {
                    ui.painter()
                        .line_segment([point(-5., dir), point(5., -dir)], line);
                }
            }
            response.clicked()
        };
        let confirm = button(ui, 2., true, Color32::from_rgb(0, 145, 58));
        let discard = button(ui, 28., false, Color32::from_rgb(193, 34, 28));
        let escape = discard
            || ui.input(|i| i.key_pressed(egui::Key::Escape) || i.pointer.secondary_pressed());
        let enter = confirm
            || !frame
                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                && ui.memory(|m| m.has_focus(id));
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let within = pointer.is_some_and(|p| v.rect.contains(p));
        let inside = pointer.is_some_and(|p| area.contains(p) || buttons.contains(p));
        let canvas_click = within && !inside && canvas.clicked_by(egui::PointerButton::Primary);
        // A departing tab must never receive a click-away commit.
        let outside_press = ui.input(|i| i.pointer.primary_pressed())
            && !inside
            && (!within || !canvas.contains_pointer());
        let response = if frame {
            let wrap = t.frame().unwrap().wrap;
            ui.painter()
                .rect_filled(area, 0., ui.visuals().extreme_bg_color);
            ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                ui.set_clip_rect(area.intersect(v.rect));
                egui::ScrollArea::new([!wrap, true])
                    .id_salt(id)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let width = if wrap {
                            ui.available_width()
                        } else {
                            ui.painter()
                                .layout_no_wrap(
                                    t.value.clone(),
                                    egui::TextStyle::Body.resolve(ui.style()),
                                    Color32::WHITE,
                                )
                                .size()
                                .x
                                .max(size.x)
                                + 12.
                        };
                        ui.add(
                            multiline(ui, &mut t.value)
                                .id(id)
                                .desired_width(width)
                                .min_size(Vec2::new(width, size.y))
                                .margin(0.),
                        )
                    })
                    .inner
            })
            .inner
        } else {
            ui.put(area, egui::TextEdit::singleline(&mut t.value).id(id))
        };
        if first {
            response.request_focus();
            let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(0),
                CCursor::new(t.value.chars().count()),
            )));
            state.store(ui.ctx(), id);
            e.inline = Some(false);
            ui.ctx().request_repaint();
        } else if escape
            || (outside_press && !response.contains_pointer())
            || (!inside
                && !enter
                && !canvas_click
                && response.lost_focus()
                && !ui.input(|i| i.pointer.primary_down()))
        {
            response.surrender_focus();
            e.inline = None;
            e.draft = Some(k.read(s));
            self.status = "Text edit canceled".into();
        } else if enter || canvas_click {
            let item = Item::Text(t.clone());
            if item.valid() {
                response.surrender_focus();
                e.inline = None;
                if item != k.read(s) {
                    let mut dst = s.clone();
                    item.put(&mut dst, Some(*k));
                    self.commit_drawing(&mut e, &dst);
                }
            } else {
                self.status = "Enter nonempty text or press Esc".into();
                response.request_focus();
            }
        }
        self.drawing = e;
    }
}
