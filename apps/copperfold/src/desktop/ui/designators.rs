use super::*;
use crate::desktop::surface;
use eda_model::{BoardComponent, pcb::DesignatorStyle};

pub(super) struct Editor {
    original: BoardComponent,
    dimensions: [String; 4],
    rotation: eda_model::Angle,
    visible: bool,
}
impl From<&BoardComponent> for Editor {
    fn from(part: &BoardComponent) -> Self {
        let style = eda_engine::legend::editable_style(part);
        Self {
            original: part.clone(),
            dimensions: [style.offset.x, style.offset.y, style.height, style.stroke]
                .map(selection::width_mm),
            rotation: style.rotation,
            visible: style.visible,
        }
    }
}
impl Editor {
    fn style(&self) -> Option<DesignatorStyle> {
        let [x, y, height, stroke] = self
            .dimensions
            .each_ref()
            .map(|v| eda_model::units::parse_length(v, Unit::Millimeter).ok());
        let style = DesignatorStyle {
            offset: Point::new(x?, y?),
            height: height?,
            stroke: stroke?,
            rotation: self.rotation,
            visible: self.visible,
        };
        style.valid().then_some(style)
    }
}
impl DesktopApp {
    pub(super) fn designator_dialog(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.designator_editor else {
            return;
        };
        let part = self
            .state
            .as_ref()
            .and_then(|s| s.pcb.components.iter().find(|c| c.id == d.original.id));
        let bounds = self
            .state
            .as_ref()
            .and_then(|s| {
                s.footprints
                    .footprints
                    .iter()
                    .find(|f| f.id == d.original.footprint_id)
            })
            .map(eda_engine::geometry::footprint_bounds);
        let current = part == Some(&d.original);
        let mut cmd = None;
        let modal = surface::dialog(ctx, "pcb_designator_style").show(ctx, |ui| {
            ui.heading(format!("{} · Overlay Designator", d.original.designator));
            if !current {
                ui.label("Component changed while editing.");
                if let Some(part) = part
                    && ui.button("Reload Component").clicked()
                {
                    *d = part.into();
                }
            }
            ui.checkbox(&mut d.visible, "Show designator on overlay");
            if ui.button("Autoposition · Center-Above").clicked()
                && let (Some((a, b)), Some(style)) = (bounds, d.style())
            {
                let width =
                    (style.height - style.stroke) * d.original.designator.chars().count() as i64;
                d.rotation = 0.into();
                d.dimensions[0] = selection::width_mm((a.x + b.x - width) / 2);
                d.dimensions[1] = selection::width_mm(b.y + style.stroke);
            }
            ui.label("Manual position relative to the footprint origin");
            egui::Grid::new("legend_properties").show(ui, |ui| {
                for (label, field) in [
                    "Offset X (mm)",
                    "Offset Y (mm)",
                    "Text height (mm)",
                    "Stroke width (mm)",
                ]
                .into_iter()
                .zip(&mut d.dimensions)
                {
                    ui.label(label);
                    ui.add(egui::TextEdit::singleline(field).desired_width(104.));
                    ui.end_row();
                }
                ui.label("Text rotation");
                egui::ComboBox::from_id_salt("text_rotation")
                    .selected_text(format!("{}°", d.rotation))
                    .show_ui(ui, |ui| {
                        for angle in [0, 90, 180, 270] {
                            ui.selectable_value(&mut d.rotation, angle.into(), format!("{angle}°"));
                        }
                    });
                ui.end_row();
            });
            let style = d.style();
            if style.is_none() {
                ui.label(
                    "Enter valid offsets and a positive stroke narrower than the text height.",
                );
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(current && style.is_some(), egui::Button::new("Apply"))
                    .clicked()
                {
                    cmd = Some(Command::SetDesignatorStyle {
                        component_id: d.original.id,
                        style,
                    });
                }
                if ui
                    .add_enabled(
                        current && d.original.legend.is_some(),
                        egui::Button::new("Restore Default"),
                    )
                    .clicked()
                {
                    cmd = Some(Command::SetDesignatorStyle {
                        component_id: d.original.id,
                        style: None,
                    });
                }
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        if cmd.is_some_and(|cmd| self.execute_result(cmd)) || modal.should_close() {
            self.designator_editor = None;
        }
    }
}

pub(super) struct Drag {
    original: BoardComponent,
    style: DesignatorStyle,
    grab: Point,
    resize: bool,
}
impl DesktopApp {
    pub(super) fn legend_canvas(
        &mut self,
        r: &egui::Response,
        p: &egui::Painter,
        v: &View,
        s: &ProjectState,
        labels: &[(Id, Rect)],
    ) -> bool {
        if self.tool != Tool::Select || self.dragging || self.primitive.placing {
            return false;
        }
        let pointer = r.ctx.input(|i| i.pointer.press_origin()).or(r.hover_pos());
        if self.pcb_ui.legend.is_none()
            && self.pcb_ui.filter.other
            && self.pcb_ui.filter.components
            && let Some(pos) = pointer
            && let Some(&(id, rect)) = labels
                .iter()
                .rev()
                .find(|(id, b)| b.expand(2.).contains(pos) && self.allows(*id))
            && self.admit("Component", r.drag_started() && self.selection.contains(id))
            && let Some(c) = s.pcb.components.iter().find(|c| c.id == id)
            && self.pick_layer(if c.bottom {
                Layer::BottomCopper
            } else {
                Layer::TopCopper
            })
        {
            let handle = rect.right_top();
            p.rect_stroke(
                rect,
                0.,
                Stroke::new(1., Color32::LIGHT_GREEN),
                egui::StrokeKind::Outside,
            );
            p.rect_filled(
                Rect::from_center_size(handle, Vec2::splat(6.)),
                0.,
                Color32::LIGHT_GREEN,
            );
            if r.clicked() {
                self.selection.replace(Some(id));
                self.designator_editor = Some(c.into());
                return true;
            }
            if r.drag_started_by(egui::PointerButton::Primary) {
                let q = v.native(pos, 0.);
                let anchor = v.native(rect.left_bottom(), 0.);
                let mut style = eda_engine::legend::editable_style(c);
                let resize = pos.distance(handle) < 5.;
                let grab = if c.legend.is_none() && !self.plotted_legend && !resize {
                    style.rotation = if c.bottom { c.rotation } else { -c.rotation };
                    Point::new(q.x - anchor.x, q.y - anchor.y)
                } else {
                    let start = symbol_world(c.position, style.offset, (c.rotation, c.bottom));
                    Point::new(q.x - start.x, q.y - start.y)
                };
                self.pcb_ui.legend = Some(Drag {
                    original: c.clone(),
                    grab,
                    resize,
                    style,
                });
            }
        }
        let Some(d) = &mut self.pcb_ui.legend else {
            return false;
        };
        if r.secondary_clicked() || !s.pcb.components.contains(&d.original) {
            self.pcb_ui.legend = None;
            return true;
        }
        let mut c = d.original.clone();
        if r.ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            d.style.rotation = d.style.rotation
                + self
                    .preferences
                    .step()
                    .reflected(r.ctx.input(|i| i.modifiers.shift));
        }
        if let Some(pos) = r.interact_pointer_pos() {
            let q = v.native(pos, self.grid);
            let local = eda_engine::geometry::rotate(
                Point::new(q.x - c.position.x - d.grab.x, q.y - c.position.y - d.grab.y),
                -c.rotation,
                false,
            );
            let local = Point::new(if c.bottom { -local.x } else { local.x }, local.y);
            if d.resize {
                let distance = (local.x.abs_diff(d.style.offset.x) as f64)
                    .hypot(local.y.abs_diff(d.style.offset.y) as f64);
                d.style.height = (distance / (c.designator.len() as f64).hypot(1.)) as i64;
            } else {
                d.style.offset = local;
            }
            c.legend = Some(d.style);
            for stroke in eda_engine::legend::designator(&c) {
                let ends =
                    [stroke.from, stroke.to].map(|q| v.screen(Point::new(q.x as i64, q.y as i64)));
                p.line_segment(
                    ends,
                    Stroke::new(
                        (stroke.width as f32 * v.camera.scale / NATIVE_PER_MM).max(1.),
                        Color32::LIGHT_GREEN,
                    ),
                );
            }
        }
        if r.drag_stopped() {
            let style = d.style;
            self.pcb_ui.legend = None;
            self.execute(Command::SetDesignatorStyle {
                component_id: c.id,
                style: Some(style),
            });
        }
        true
    }
}
