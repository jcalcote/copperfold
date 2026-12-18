use super::*;
use eda_engine::generic::evidence::{self, Evidence};

#[derive(Default)]
pub(super) struct Import {
    data: Evidence,
    review: bool,
}
impl Import {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, spec: &mut Spec) {
        if spec.physical.is_none() {
            return;
        }
        ui.collapsing("Review datasheet dimensions", |ui| self.contents(ui, spec));
    }
    fn contents(&mut self, ui: &mut egui::Ui, spec: &mut Spec) {
        let old = self.data.clone();
        let e = &mut self.data;
        if e.unit.is_empty() {
            e.unit = "mm".into();
            e.page = 1;
        }
        ui.label("Paste mapped rows from the drawing. Use nominal, nominal ± tolerance or min nominal max. Use – for an unknown limit.");
        ui.small(format!(
            "Fields · {}",
            evidence::keys(spec).unwrap_or_default().join(", ")
        ));
        egui::Grid::new("drawing_source").show(ui, |ui| {
            for (name, v) in [
                ("Document", &mut e.document),
                ("Revision", &mut e.revision),
                ("Drawing", &mut e.drawing),
            ] {
                ui.label(name);
                ui.add_sized([282., 20.], egui::TextEdit::singleline(v));
                ui.end_row();
            }
        });
        ui.horizontal(|ui| {
            ui.label("Page");
            ui.add(egui::DragValue::new(&mut e.page).range(1..=100000));
            for unit in ["mm", "µm", "mil", "in"] {
                ui.selectable_value(&mut e.unit, unit.into(), unit);
            }
        });
        ui.add(
            egui::TextEdit::multiline(&mut e.table)
                .desired_rows(4)
                .desired_width(430.)
                .hint_text("height = 12.5 ± 0.5\npitch = 4.9 5 5.1"),
        );
        if old != *e {
            self.review = false;
        }
        ui.horizontal(|ui| {
            if ui.button("Preview dimensions").clicked() {
                self.review = true;
            }
            if ui.button("Discard").clicked() {
                *self = Default::default();
            }
        });
        if self.review {
            match evidence::propose(spec, &self.data) {
                Err(err) => {
                    ui.colored_label(Color32::ORANGE, format!("{err:#}"));
                }
                Ok(proposal) => {
                    ui.small("Minimum / nominal / maximum");
                    for row in &proposal.changes {
                        ui.label(row);
                    }
                    if !proposal.unchanged.is_empty() {
                        ui.colored_label(
                            Color32::ORANGE,
                            format!("Retained from draft · {}", proposal.unchanged.join(", ")),
                        );
                    }
                    ui.label("Replaces limits on listed dimensions and clears review and ordering. Verify against the drawing.");
                    if ui.button("Use in draft").clicked() {
                        *spec = proposal.spec;
                        *self = Default::default();
                    }
                }
            }
        }
    }
}
