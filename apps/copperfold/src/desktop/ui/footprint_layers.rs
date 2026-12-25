use eda_model::{Footprint, FootprintLibrary, footprint_view::*};
use eframe::egui::{self, Color32, Ui};

#[derive(Default)]
pub(super) struct Panel {
    pub open: bool,
    edit: Option<(Option<usize>, Mechanical)>,
    error: String,
}
pub(super) fn eye(ui: &mut Ui, visible: &mut bool) {
    visibility_eye(ui, visible, "layer");
}
pub(super) fn visibility_eye(ui: &mut Ui, visible: &mut bool, field: &str) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(24., 20.), egui::Sense::click());
    if response.clicked() {
        *visible = !*visible;
    }
    let ink = ui.style().interact_selectable(&response, *visible);
    let stroke = ink.fg_stroke;
    ui.painter().rect_filled(rect, 4., ink.bg_fill);
    let center = rect.center();
    let path = [
        (-8., 0.),
        (-4., -4.),
        (0., -5.),
        (4., -4.),
        (8., 0.),
        (4., 4.),
        (0., 5.),
        (-4., 4.),
    ]
    .map(|(x, y)| center + egui::vec2(x, y));
    ui.painter()
        .add(egui::Shape::closed_line(path.to_vec(), stroke));
    if *visible {
        ui.painter().circle_filled(center, 2.6, stroke.color);
    } else {
        ui.painter().line_segment(
            [center - egui::vec2(7., 7.), center + egui::vec2(7., 7.)],
            stroke,
        );
    }
    response.on_hover_text(format!(
        "{} {field}",
        if *visible { "Hide" } else { "Show" }
    ));
}
pub(super) fn style(ui: &mut Ui, s: &mut Style) {
    eye(ui, &mut s.visible);
    ui.color_edit_button_srgb(&mut s.color);
}
fn automatic(role: &str, number: u16, side: &str) -> String {
    if role == "Unassigned" {
        format!("Mechanical {number}")
    } else {
        format!("{side}{role}")
    }
}
fn side(ui: &mut Ui, title: &str, l: &mut Layer) {
    ui.horizontal(|ui| {
        ui.label(title);
        ui.add(egui::DragValue::new(&mut l.number));
        ui.add(egui::TextEdit::singleline(&mut l.name).desired_width(110.));
    });
}
pub(super) fn paint(s: Style) -> Option<Color32> {
    let [r, g, b] = s.color;
    s.visible.then_some(Color32::from_rgb(r, g, b))
}
pub(super) fn pad(v: &Profile, p: &eda_model::FootprintPad) -> Option<Color32> {
    paint(
        v.standard[if p.drill > 0 || p.layer_mask == 3 {
            8
        } else if p.layer_mask == 2 {
            1
        } else {
            0
        }],
    )
}
pub(super) fn outline(v: &Profile, name: &str) -> Option<Color32> {
    v.mechanical.iter().find(|m| m.role == name).map_or(
        Some(if name == "Assembly" {
            Color32::LIGHT_BLUE
        } else {
            Color32::LIGHT_GREEN
        }),
        |m| paint(m.first.style),
    )
}
fn add(ui: &mut Ui, new: &mut Option<bool>) {
    for (pair, label) in [
        (false, "Add Mechanical Layer"),
        (true, "Add Component Layer Pair"),
    ] {
        if ui.button(label).clicked() {
            *new = Some(pair);
            ui.close()
        }
    }
}
impl Panel {
    pub fn cancel_edit(&mut self) {
        self.edit = None;
        self.error.clear();
    }
    pub fn toggle(&mut self, ui: &mut Ui) {
        if !ui.ctx().text_edit_focused()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::L))
        {
            self.open = !self.open;
        }
        ui.toggle_value(&mut self.open, "View Configuration  L");
    }
    pub fn show(&mut self, ui: &mut Ui, f: &mut Footprint, lib: &FootprintLibrary) {
        let mut v = f.details.view.clone().unwrap_or_default();
        let before = v.clone();
        let mut new = None;
        let mut remove = None;
        let mut reveal = false;
        let heading = ui.add(egui::Label::new("Layers & Colors").sense(egui::Sense::click()));
        heading.context_menu(|ui| add(ui, &mut new));
        ui.menu_button("Add…", |ui| add(ui, &mut new));
        ui.small("Pad and overlay colors · mask and paste definitions only");
        for (label, s) in STANDARD.into_iter().zip(&mut v.standard) {
            ui.horizontal(|ui| {
                style(ui, s);
                let r = ui.add(egui::Label::new(label).sense(egui::Sense::click()));
                r.context_menu(|ui| add(ui, &mut new));
            });
        }
        for (i, m) in v.mechanical.iter_mut().enumerate() {
            ui.separator();
            ui.strong(format!(
                "{} · {}",
                m.role,
                if m.bottom.is_some() {
                    "Pair"
                } else {
                    "Mechanical"
                }
            ));
            if !matches!(m.role.as_str(), "Assembly" | "Courtyard") {
                ui.small("Definition only");
            }
            let mut edit = false;
            let pair = m.bottom.is_some();
            for (k, l) in std::iter::once(&mut m.first)
                .chain(&mut m.bottom)
                .enumerate()
            {
                ui.horizontal(|ui| {
                    style(ui, &mut l.style);
                    let label = format!(
                        "{}{} · {}",
                        if !pair {
                            ""
                        } else if k == 0 {
                            "Top "
                        } else {
                            "Bottom "
                        },
                        l.number,
                        l.name
                    );
                    let r = ui.add(egui::Label::new(label).sense(egui::Sense::click()));
                    edit |= r.double_clicked();
                    r.context_menu(|ui| {
                        if ui.button("Edit Layer").clicked() {
                            edit = true;
                            ui.close()
                        }
                        if ui.button("Delete Layer").clicked() {
                            remove = Some(i);
                            ui.close()
                        }
                        add(ui, &mut new);
                    });
                });
            }
            if edit {
                reveal = true;
                self.edit = Some((Some(i), m.clone()));
                self.error.clear()
            }
        }
        if let Some(pair) = new {
            let mut free = (1..=u16::MAX).filter(|n| {
                !v.mechanical
                    .iter()
                    .chain(
                        lib.profile
                            .iter()
                            .chain(
                                lib.footprints
                                    .iter()
                                    .filter_map(|f| f.details.view.as_ref()),
                            )
                            .flat_map(|p| &p.mechanical),
                    )
                    .any(|m| m.numbers().contains(&Some(*n)))
            });
            let mut layer = || {
                let number = free.next().unwrap_or(0);
                Layer {
                    number,
                    name: format!("Mechanical {number}"),
                    style: Style::new([65, 170, 235]),
                }
            };
            self.edit = Some((
                None,
                Mechanical {
                    role: "Unassigned".into(),
                    first: layer(),
                    bottom: pair.then(layer),
                },
            ));
            self.error.clear();
            reveal = true;
        }
        let occupied = |m: &Mechanical| {
            m.geometry(f)
                || lib.footprints.iter().any(|other| {
                    m.geometry(other)
                        || other.id != f.id
                            && other.details.view.as_ref().is_some_and(|p| {
                                p.mechanical.iter().any(|x| x.numbers() == m.numbers())
                            })
                })
        };
        if let Some(i) = remove {
            self.edit = None;
            if occupied(&v.mechanical[i]) {
                self.error = "Layer in use by geometry or another footprint".into()
            } else {
                v.mechanical.remove(i);
                self.error.clear()
            }
        }
        if let Some((index, m)) = &mut self.edit {
            ui.separator();
            ui.strong("Edit Layer");
            let pair = m.bottom.is_some();
            let old = m.clone();
            egui::ComboBox::from_label("Layer Type")
                .selected_text(&m.role)
                .show_ui(ui, |ui| {
                    for role in if pair { PAIR } else { SINGLE } {
                        ui.selectable_value(&mut m.role, role.to_string(), *role);
                    }
                });
            side(ui, if pair { "Top" } else { "Layer" }, &mut m.first);
            if let Some(b) = &mut m.bottom {
                side(ui, "Bottom", b)
            }
            for (k, (before, after)) in std::iter::once(&old.first)
                .chain(&old.bottom)
                .zip(std::iter::once(&mut m.first).chain(&mut m.bottom))
                .enumerate()
            {
                let prefix = if !pair {
                    ""
                } else if k == 0 {
                    "Top "
                } else {
                    "Bottom "
                };
                if before.name == after.name
                    && before.name == automatic(&old.role, before.number, prefix)
                {
                    after.name = automatic(&m.role, after.number, prefix)
                }
            }
            let save = ui.button("OK").clicked();
            let cancel = ui.button("Cancel Edit").clicked();
            reveal |= save;
            if save {
                let mut next = v.clone();
                let result = (|| {
                    if let Some(i) = *index {
                        let old = next
                            .mechanical
                            .get_mut(i)
                            .ok_or("Layer changed. Reopen Edit Layer.")?;
                        if occupied(old) && (old.role != m.role || old.numbers() != m.numbers()) {
                            return Err("Layer in use by geometry or another footprint".to_string());
                        }
                        *old = m.clone();
                    } else {
                        next.mechanical.push(m.clone())
                    }
                    let mapped = lib.resolve_profile(next.clone(), Some(f.id))?;
                    if next != mapped {
                        return Err(
                            "Type already assigned in library. Use its existing numbers.".into(),
                        );
                    }
                    Ok(next)
                })();
                match result {
                    Ok(next) => {
                        v = next;
                        self.edit = None;
                        self.error.clear()
                    }
                    Err(e) => self.error = e,
                }
            } else if cancel {
                self.edit = None;
                self.error.clear()
            }
        }
        if !self.error.is_empty() {
            ui.colored_label(Color32::ORANGE, &self.error);
        }
        if reveal {
            ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
        }
        if v != before {
            f.details.view = Some(v)
        }
    }
}
