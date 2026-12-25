use super::*;
use properties::{axis, number};

#[derive(Default)]
pub(super) struct Panel {
    pub(super) context: Option<usize>,
    pub(super) focus: Option<usize>,
    pub(super) search: String,
    pub(super) cell: usize,
    row: usize,
    invalid: bool,
    file_error: String,
}
impl Panel {
    pub(super) fn valid(&self) -> bool {
        !self.invalid
    }
    pub(super) fn fields(&mut self, ui: &mut egui::Ui, g: &mut SheetGraphic, placing: bool) {
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Search")
                .desired_width(ui.available_width()),
        );
        let query = self.search.to_lowercase();
        let show = |s: &str| s.contains(&query);
        if !placing {
            ui.checkbox(&mut g.style.locked, "Locked");
        }
        ui.add_enabled_ui(!g.style.locked, |ui| {
            if g.kind==Image {picture::fields(ui,g,placing,&query,&mut self.file_error);return;}
            if !placing && !matches!(g.kind, Line|Polygon|Bezier) &&
                show("location center angle radius radii dimensions width height start end x y"){
                egui::CollapsingHeader::new("Location").default_open(true).show(ui,|ui|{
                    egui::Grid::new("geometry").show(ui,|ui|{
                        match g.kind{
                            Circle|Arc=>self.radial(ui,g),
                            _=>{
                                let ellipse=g.kind==Ellipse;
                                axis(ui,"X",if ellipse{"X Radius"}else{"Width"},&mut g.start.x,&mut g.end.x,g.kind);
                                axis(ui,"Y",if ellipse{"Y Radius"}else{"Height"},&mut g.start.y,&mut g.end.y,g.kind);
                            }
                        }
                    });
                });
            }
            if show("properties corner radius line border width color opacity transparency style fill hatch"){
                egui::CollapsingHeader::new("Properties").default_open(true).show(ui,|ui|appearance(ui,g));
            }
            if !placing && matches!(g.kind,Line|Polygon|Bezier) && show("location vertices vertex coordinates controls x y start end"){
                let title=if g.kind==Bezier{"Location · Cubic controls"}else{"Location · Vertices"};
                let mut h=egui::CollapsingHeader::new(title).default_open(true);
                if self.focus.is_some(){h=h.open(Some(true));}
                h.show(ui,|ui|self.table(ui,g));
            }
        });
    }
    fn radial(&mut self, ui: &mut egui::Ui, g: &mut SheetGraphic) {
        let circle = g.kind == Circle;
        let mut s = if circle {
            placement::place_arc(g.start, g.end, g.end)
        } else if let Some(s) = sweep(g) {
            s
        } else {
            return;
        };
        let mut center = s.center_point();
        let mut radius = s.radius.round() as i64;
        let moved = number(ui, "X", &mut center.x, 1.) | number(ui, "Y", &mut center.y, 1.);
        let resized = number(ui, "Radius", &mut radius, 1.);
        let mut changed = false;
        if !circle {
            let mut start = (-s.start.to_degrees()).rem_euclid(360.);
            let mut end = (-(s.start + s.angle).to_degrees()).rem_euclid(360.);
            for (label, v) in [("Start angle", &mut start), ("End angle", &mut end)] {
                ui.label(label);
                changed |= ui
                    .add(
                        egui::DragValue::new(v)
                            .max_decimals(5)
                            .suffix("°")
                            .update_while_editing(false),
                    )
                    .changed();
                ui.end_row();
            }
            if changed {
                s.start = -start.to_radians();
                s.angle = Sweep::sweep(s.start, -end.to_radians(), s.angle > 0.);
            }
            ui.label("Sweep");
            ui.label(if s.angle < 0. {
                "Counterclockwise"
            } else {
                "Clockwise"
            });
            ui.end_row();
        }
        if moved || resized || changed {
            if moved {
                s.center = [center.x as f64, center.y as f64];
            }
            if resized {
                s.radius = radius as f64;
            }
            let mut next = g.clone();
            if circle {
                next.start = center;
                next.end = s.point(0.);
                next.collapsed = false;
            } else {
                s.apply(&mut next)
            }
            self.invalid = radius <= 0 || !next.valid();
            if !self.invalid {
                *g = next;
            }
        }
    }
    fn table(&mut self, ui: &mut egui::Ui, g: &mut SheetGraphic) {
        let n = g.controls.len() + 2;
        self.row = self.row.min(n - 1);
        self.focus = self.focus.filter(|&i| i < n);
        let cubic = g.kind == Bezier;
        let size = ui.spacing().interact_size.y;
        let label = if cubic { 52. } else { 34. };
        let cell = ((ui.available_width() - label - 27.) / 2.).max(52.);
        ui.horizontal(|ui| {
            for (text, width) in [("Index", label), ("X (mm)", cell), ("Y (mm)", cell)] {
                ui.add_sized([width, size], egui::Label::new(text));
            }
        });
        let mut scroll = egui::ScrollArea::vertical()
            .max_height(6. * size)
            .id_salt("rows");
        if let Some(i) = self.focus {
            self.row = i;
            scroll = scroll.vertical_scroll_offset(i as f32 * (size + ui.spacing().item_spacing.y));
        }
        scroll.show_rows(ui, size, n, |ui, range| {
            for i in range {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        let name = if cubic {
                            ["Start", "C1", "C2", "End"][i].to_owned()
                        } else {
                            (i + 1).to_string()
                        };
                        if ui
                            .add_sized([label, size], egui::Button::selectable(self.row == i, name))
                            .clicked()
                        {
                            self.row = i;
                        }
                        let pt = g.point_mut(i);
                        for v in [&mut pt.x, &mut pt.y] {
                            let mut mm = *v as f64 * 0.00000254;
                            let r = ui.add_sized(
                                [cell, size],
                                egui::DragValue::new(&mut mm)
                                    .speed(0.01)
                                    .max_decimals(6)
                                    .update_while_editing(false),
                            );
                            if r.clicked() || r.has_focus() || r.changed() {
                                self.row = i;
                            }
                            if r.changed() {
                                *v = (mm / 0.00000254).round() as i64;
                            }
                            if self.focus == Some(i) {
                                r.request_focus();
                                r.scroll_to_me(Some(egui::Align::Center));
                                self.focus = None;
                            }
                        }
                    })
                });
            }
        });
        if !cubic {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(n < SheetGraphic::MAX_POINTS, egui::Button::new("Add"))
                    .clicked()
                {
                    let pt = *g.point_mut(self.row);
                    if edit_row(g, self.row, Some(pt)) {
                        self.row += 1;
                        self.focus = Some(self.row);
                        self.invalid = false;
                    }
                }
                if ui
                    .add_enabled(
                        n > if g.kind == Polygon { 3 } else { 2 },
                        egui::Button::new("Delete"),
                    )
                    .clicked()
                {
                    if edit_row(g, self.row, None) {
                        self.row = self.row.min(n - 2);
                        self.invalid = false;
                    } else {
                        ui.label("Keep distinct corners");
                    }
                }
                ui.weak(format!("{} / {n}", self.row + 1));
            });
        }
    }
}
pub(super) fn opacity(ui: &mut egui::Ui, a: &mut u8) {
    ui.horizontal_wrapped(|ui| {
        let mut t = 100. - f64::from(*a) * 100. / 255.;
        ui.label("Transparency");
        if ui
            .add(egui::DragValue::new(&mut t).range(0.0..=100.).suffix("%"))
            .changed()
        {
            *a = ((100. - t) * 2.55).round() as u8;
        }
    });
}

pub(super) fn appearance(ui: &mut egui::Ui, g: &mut SheetGraphic) {
    if let Some(radius) = &mut g.corner_radius {
        egui::Grid::new("rounding").show(ui, |ui| {
            number(ui, "Corner radius", radius, 1.);
        });
    }
    ui.horizontal_wrapped(|ui| {
        let label = if matches!(g.kind, Line | Bezier) {
            "Line"
        } else {
            "Border"
        };
        ui.checkbox(&mut g.style.border, label);
        let mut width = g.width_mm();
        if ui
            .add(
                egui::DragValue::new(&mut width)
                    .speed(0.01)
                    .max_decimals(6)
                    .suffix(" mm")
                    .update_while_editing(false),
            )
            .changed()
        {
            let nm = (width * 1e6).round() as u32;
            g.width_um = nm / 1000;
            g.style.extra_nm = (nm % 1000) as u16;
        }
        ui.color_edit_button_srgb(&mut g.color);
    });
    if g.kind == Image {
        return;
    }
    if g.style.border {
        ui.horizontal_wrapped(|ui| {
            ui.label("Line Style");
            use PenStyle::*;
            combo(
                ui,
                "pen",
                &mut g.style.pen,
                &[
                    (Solid, "Solid"),
                    (Dash, "Dash"),
                    (Dot, "Dot"),
                    (DashDot, "Dash Dot"),
                    (DashDotDot, "Dash Dot Dot"),
                ],
            );
        });
        opacity(ui, &mut g.style.alpha);
    }
    ui.horizontal_wrapped(|ui| {
        let mut enabled = g.style.fill.is_some();
        if ui.checkbox(&mut enabled, "Fill").changed() {
            g.style.fill = enabled.then_some(GraphicFill {
                style: FillStyle::Solid,
                color: [255, 244, 181],
                alpha: 255,
            });
        }
        if let Some(fill) = &mut g.style.fill {
            ui.color_edit_button_srgb(&mut fill.color);
            use FillStyle::*;
            combo(
                ui,
                "fill",
                &mut fill.style,
                &[
                    (Solid, "Solid"),
                    (Hatch, "Hatch"),
                    (ReverseHatch, "Reverse Hatch"),
                    (CrossHatch, "Cross Hatch"),
                ],
            );
        }
    });
    if let Some(fill) = &mut g.style.fill {
        opacity(ui, &mut fill.alpha);
    }
}
fn combo<T: Copy + Eq>(ui: &mut egui::Ui, id: &str, current: &mut T, choices: &[(T, &str)]) {
    let label = choices
        .iter()
        .find(|(value, _)| value == current)
        .unwrap()
        .1;
    egui::ComboBox::from_id_salt(id)
        .width(117.)
        .selected_text(label)
        .show_ui(ui, |ui| {
            for &(value, label) in choices {
                ui.selectable_value(current, value, label);
            }
        });
}
