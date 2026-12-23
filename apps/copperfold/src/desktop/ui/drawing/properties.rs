use super::*;

pub(super) fn placement_valid(item: &Item) -> bool {
    match item {
        Item::Figure(f) => (10..=5000).contains(&f.width_um),
        _ => item.valid(),
    }
}
fn number(ui: &mut egui::Ui, label: &str, x: &mut i64, divisor: f64) -> bool {
    let mut mm = *x as f64 * 0.00000254 / divisor;
    ui.label(label);
    let changed = ui
        .add(
            egui::DragValue::new(&mut mm)
                .speed(0.1)
                .max_decimals(3)
                .suffix(" mm"),
        )
        .changed();
    if changed {
        *x = (mm * divisor / 0.00000254).round() as i64;
    }
    ui.end_row();
    changed
}
fn axis(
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
fn fields(ui: &mut egui::Ui, item: &mut Item, placing: bool) {
    ui.strong(item.name());
    ui.separator();
    match item {
        Item::Text(t) => {
            if !placing {
                ui.strong("Location");
                egui::Grid::new("string location").show(ui, |ui| {
                    number(ui, "X", &mut t.position.x, 1.);
                    number(ui, "Y", &mut t.position.y, 1.);
                });
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Rotation");
                for angle in [0, 90, 180, 270] {
                    ui.selectable_value(&mut t.rotation, angle, format!("{angle}°"));
                }
            });
            ui.strong("Text");
            string_edit(ui, t);
            egui::Grid::new("string size").show(ui, |ui| {
                number(ui, "Height", &mut t.height, 1.);
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut t.bold, "Bold");
                ui.checkbox(&mut t.italic, "Italic");
            });
            ui.strong("Justification");
            for (names, a) in [
                (["Left", "Center", "Right"], &mut t.horizontal),
                (["Top", "Middle", "Bottom"], &mut t.vertical),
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
        }
        Item::Figure(f) => {
            if !placing {
                ui.strong(match f.kind {
                    Line => "Vertices",
                    Ellipse => "Center and radii",
                    Rectangle => "Location and size",
                });
                egui::Grid::new("figure geometry").show(ui, |ui| {
                    axis(
                        ui,
                        "X",
                        if f.kind == Ellipse {
                            "X Radius"
                        } else {
                            "Width"
                        },
                        &mut f.start.x,
                        &mut f.end.x,
                        f.kind,
                    );
                    axis(
                        ui,
                        "Y",
                        if f.kind == Ellipse {
                            "Y Radius"
                        } else {
                            "Height"
                        },
                        &mut f.start.y,
                        &mut f.end.y,
                        f.kind,
                    );
                });
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(if f.kind == Line { "Line" } else { "Border" });
                ui.add(egui::DragValue::new(&mut f.width_um).suffix(" µm"));
                ui.color_edit_button_srgb(&mut f.color);
            });
        }
    }
}
fn string_edit(ui: &mut egui::Ui, t: &mut SymbolText) {
    let field = egui::TextEdit::singleline(&mut t.value).desired_width(ui.available_width());
    ui.add_enabled(t.spans.is_empty(), field);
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
        let mut e = std::mem::take(&mut self.drawing);
        if let Some(g) = &mut e.gesture {
            if matches!(g.mode, Mode::Place { .. }) {
                ui.add_enabled_ui(e.paused, |ui| fields(ui, &mut g.items[0], true));
                if e.paused {
                    let valid = placement_valid(&g.items[0]);
                    if !valid {
                        ui.colored_label(
                            Color32::LIGHT_RED,
                            "Check text, positive height or stroke (10–5000 µm).",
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
            ui.strong("Editing Text String · Enter to apply");
        } else if let (Some(item), [k]) = (&mut e.draft, e.selected.as_slice()) {
            let k = *k;
            fields(ui, item, false);
            if !item.valid() {
                ui.colored_label(
                    Color32::LIGHT_RED,
                    "Check text, height, endpoints, dimensions and stroke (10–5000 µm).",
                );
            }
            let changed = *item != k.read(&s);
            if ui
                .add_enabled(changed && item.valid(), egui::Button::new("Apply"))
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
                            Item::Text(t) => t.value,
                            Item::Figure(g) => format!("{:?}", g.kind),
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
        let at = text_rect(
            ui.painter(),
            v,
            &s.notes[match *k {
                Key::Text(i) => i,
                _ => unreachable!(),
            }],
        )
        .min
        .clamp(
            v.rect.min,
            (v.rect.max - Vec2::new(210., 25.)).max(v.rect.min),
        );
        let escape =
            ui.input(|i| i.key_pressed(egui::Key::Escape) || i.pointer.secondary_pressed());
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter)) && ui.memory(|m| m.has_focus(id));
        // Tab activation happens on release. Losing focus on the initial
        // press must never publish a draft into the departing sheet.
        let within = ui.input(|i| i.pointer.interact_pos().is_some_and(|p| v.rect.contains(p)));
        let canvas_click = within && canvas.clicked_by(egui::PointerButton::Primary);
        let outside_press =
            ui.input(|i| i.pointer.primary_pressed()) && (!within || !canvas.contains_pointer());
        let response = ui.put(
            Rect::from_min_size(at, Vec2::new(205., 24.)),
            egui::TextEdit::singleline(&mut t.value).id(id),
        );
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
            || (!enter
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
