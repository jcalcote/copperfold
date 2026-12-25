//! Draftsman component labels belong to a single assembly view.
use super::*;
use eda_model::Id;
use pubdoc::{CaptionGeometry, CaptionPosition, CaptionStyle};
#[derive(Default)]
pub(super) struct Selection {
    pub view: Option<Id>,
    pub ids: Vec<Id>,
    pub dragging: bool,
    press: egui::Pos2,
    turns: u16,
    pub cycle: bool,
    overlaps: Vec<Id>,
}

impl Selection {
    pub fn active(&self, o: &Object) -> bool {
        Some(o.id) == self.view && !self.ids.is_empty()
    }
    pub fn hide(&self, o: &mut Object) {
        for &id in &self.ids {
            o.captions
                .overrides
                .entry(id)
                .or_insert(o.captions.defaults)
                .hidden = true;
        }
    }
    pub fn pick(
        &mut self,
        c: &Preview,
        mouse: egui::Pos2,
        screen: impl Fn([f64; 2]) -> egui::Pos2,
        drag: bool,
        mods: egui::Modifiers,
    ) -> Option<Id> {
        if drag && !mods.ctrl {
            return None;
        }
        let hits = |bounds: [[f64; 2]; 2]| {
            let [a, b] = bounds.map(&screen);
            Rect::from_min_max(a, b).expand(1.).contains(mouse)
        };
        let label = |cap: &CaptionGeometry| cap.visible && hits(cap.bounds);
        // After Select Overlapped, the next Ctrl-drag must pick up the
        // selected caption even if a second label paints over it.
        let chosen = c.captions.iter().find(|cap| {
            drag && self.view == Some(cap.view) && self.ids.contains(&cap.component) && label(cap)
        });
        let cap = chosen
            .or_else(|| c.captions.iter().rev().find(|cap| label(cap)))
            .or_else(|| {
                (!drag)
                    .then(|| c.captions.iter().rev().find(|cap| hits(cap.body)))
                    .flatten()
            })?;
        self.overlaps = c
            .captions
            .iter()
            .rev()
            .filter(|v| v.view == cap.view && label(v))
            .map(|v| v.component)
            .collect();
        if let Some(i) = self.overlaps.iter().position(|id| *id == cap.component) {
            self.overlaps.rotate_left(i);
        }
        if self.view != Some(cap.view) || !mods.shift || drag {
            self.ids.clear();
        }
        self.view = Some(cap.view);
        if let Some(i) = self.ids.iter().position(|id| *id == cap.component) {
            self.ids.remove(i);
        } else {
            self.ids.push(cap.component);
        }
        self.press = mouse;
        self.dragging = drag;
        self.turns = 0;
        self.view
    }
    pub fn paint(
        &mut self,
        ui: &mut Ui,
        r: &egui::Response,
        c: &Preview,
        sh: &mut DrawingSheet,
        z: f32,
        grid: pubdoc::DrawingGrid,
    ) {
        if self.cycle && !self.overlaps.is_empty() {
            self.overlaps.rotate_left(1);
            self.ids = vec![self.overlaps[0]];
        }
        self.cycle = false;
        if self.dragging && ui.input_mut(|i| i.consume_key(i.modifiers, egui::Key::Space)) {
            self.turns = (self.turns + 90) % 360;
        }
        let screen = |[x, y]: [f64; 2]| r.rect.min + egui::vec2(x as f32, y as f32) * z;
        let painter = ui.painter_at(r.rect);
        let delta = ui
            .input(|i| i.pointer.interact_pos().map(|a| (a - self.press) / z))
            .unwrap_or_default();
        for cap in c.captions.iter() {
            let Some(o) = sh.items.iter_mut().find(|o| o.id == cap.view) else {
                continue;
            };
            let selected = self.active(o) && self.ids.contains(&cap.component);
            let stroke = egui::Stroke::new(1.4, Color32::from_rgb(16, 133, 210));
            if selected {
                let [a, b] = cap.body.map(screen);
                painter.rect_stroke(
                    Rect::from_min_max(a, b),
                    1.,
                    stroke,
                    egui::StrokeKind::Outside,
                );
            }
            let Some(texture) = c.labels.get(&cap.image) else {
                continue;
            };
            let [a, b] = cap.bounds.map(screen);
            let mut mesh = egui::Mesh::with_texture(texture.id());
            mesh.add_rect_with_uv(
                Rect::from_min_max(a, b),
                Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                Color32::WHITE,
            );
            let mut style = o.captions.style(cap.component);
            if selected && self.dragging {
                let at = grid.position([cap.at[0] + delta.x as f64, cap.at[1] + delta.y as f64]);
                if matches!(
                    style.position,
                    CaptionPosition::Fit | CaptionPosition::Silkscreen | CaptionPosition::Assembly
                ) {
                    style.height = Some(cap.height.clamp(0.1, 100.));
                }
                style.position = CaptionPosition::Manual;
                style.offset = [at[0] - cap.center[0], at[1] - cap.center[1]];
                style.rotation = cap.rotation + self.turns.into();
                if r.drag_stopped() {
                    o.captions.overrides.insert(cap.component, style);
                }
            }
            if style.position == CaptionPosition::Manual {
                let at = [
                    cap.center[0] + style.offset[0],
                    cap.center[1] + style.offset[1],
                ];
                mesh.rotate(
                    egui::emath::Rot2::from_angle(
                        (cap.rotation.degrees() as f32 - style.rotation.degrees() as f32)
                            .to_radians(),
                    ),
                    screen(cap.at),
                );
                mesh.translate(screen(at) - screen(cap.at));
            }
            if selected {
                painter.rect_stroke(
                    mesh.calc_bounds().expand(2.),
                    1.,
                    stroke,
                    egui::StrokeKind::Outside,
                );
            }
            painter.add(mesh);
        }
        if r.drag_stopped() {
            self.dragging = false;
        }
    }
    pub fn controls(&self, ui: &mut Ui, o: &mut Object, s: &ProjectState) {
        let active = self.active(o);
        let panel = egui::CollapsingHeader::new("Component Display Properties").default_open(true);
        panel.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut o.captions.bom, false, "Designator");
                ui.selectable_value(&mut o.captions.bom, true, "BOM position");
            });
            if active {
                if self.ids.len() == 1 {
                    if let Some(c) = s.pcb.components.iter().find(|c| c.id == self.ids[0]) {
                        ui.strong(&c.designator);
                    }
                } else {
                    ui.label(format!("{} components", self.ids.len()));
                }
                if ui.button("Use view defaults").clicked() {
                    for id in &self.ids {
                        o.captions.overrides.remove(id);
                    }
                    return;
                }
            } else {
                ui.label("View defaults");
                ui.small(
                    "Click a component to override. Ctrl-drag a caption and press Space to rotate.",
                );
                o.captions.overrides.retain(|id, _| {
                    if s.pcb.components.iter().any(|c| c.id == *id) {
                        return true;
                    }
                    ui.colored_label(Color32::YELLOW, format!("Missing component {id}"));
                    !ui.push_id(*id, |ui| ui.button("Remove missing override").clicked())
                        .inner
                });
                if !o.captions.overrides.is_empty()
                    && ui.button("Reset component overrides").clicked()
                {
                    o.captions.overrides.clear();
                }
            }
            let mut style = if active {
                o.captions.style(self.ids[0])
            } else {
                o.captions.defaults
            };
            let before = style;
            controls(ui, &mut style);
            if before != style {
                if active {
                    for &id in &self.ids {
                        let v = o
                            .captions
                            .overrides
                            .entry(id)
                            .or_insert(o.captions.defaults);
                        if before.hidden != style.hidden {
                            v.hidden = style.hidden;
                        }
                        if before.position != style.position {
                            v.position = style.position;
                        }
                        if before.offset != style.offset {
                            v.offset = style.offset;
                        }
                        if before.rotation != style.rotation {
                            v.rotation = style.rotation;
                        }
                        if before.height != style.height {
                            v.height = style.height;
                        }
                        if before.color != style.color {
                            v.color = style.color;
                        }
                    }
                } else {
                    o.captions.defaults = style;
                }
            }
        });
    }
}
fn controls(ui: &mut Ui, style: &mut CaptionStyle) {
    let mut visible = !style.hidden;
    if ui.checkbox(&mut visible, "Show caption").changed() {
        style.hidden = !visible;
    }
    let opts = CaptionPosition::OPTIONS;
    egui::ComboBox::from_label("Position")
        .selected_text(
            opts.iter()
                .find(|(pos, _)| *pos == style.position)
                .unwrap()
                .1,
        )
        .show_ui(ui, |ui| {
            for (pos, label) in opts {
                ui.selectable_value(&mut style.position, pos, label);
            }
        });
    if style.position == CaptionPosition::Manual {
        super::properties::pair(ui, "Offset", &mut style.offset, -3000.);
    }
    if !matches!(
        style.position,
        CaptionPosition::Assembly | CaptionPosition::Silkscreen
    ) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(format!("Rotate {}°", style.rotation)).clicked() {
                style.rotation = style.rotation + 90.into();
            }
            let mut auto = style.height.is_none();
            if ui.checkbox(&mut auto, "Auto size").changed() {
                style.height = (!auto).then_some(2.7);
            }
            if let Some(h) = &mut style.height {
                ui.add(
                    DragValue::new(h)
                        .range(0.1..=100.)
                        .speed(0.05)
                        .suffix(" mm"),
                );
            }
        });
    }
    ui.color_edit_button_srgb(&mut style.color);
}
