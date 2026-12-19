use super::*;
use crate::desktop::surface;
use eda_model::{BoardComponent, pcb::DesignatorStyle};

pub(super) struct Editor {
    original: BoardComponent,
    dimensions: [String; 4],
    rotation: u16,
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
                            ui.selectable_value(&mut d.rotation, angle, format!("{angle}°"));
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
