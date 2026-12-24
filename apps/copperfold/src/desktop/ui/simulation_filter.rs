//! A page-local filter. Preserve provider order, identity and pagination.
use super::*;
use eda_engine::simulation::discovery::{Device, Entry, Index};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Coverage {
    Yes,
    No,
    Unknown,
}
#[derive(Default)]
pub(super) struct Filter {
    active: Option<Coverage>,
    column: bool,
    draft: Option<bool>,
    query: String,
    pub index: Arc<Index>,
    pub placing: Option<Id>,
}
impl Filter {
    pub fn clear(&mut self) {
        self.active = None;
    }
    pub fn allows(&self, c: Coverage) -> bool {
        self.active.is_none_or(|a| a == c)
    }
    pub fn visible_count(&self, coverage: &[Coverage]) -> usize {
        coverage.iter().filter(|c| self.allows(**c)).count()
    }
    pub fn supplier(&self, d: &Device) -> Coverage {
        if self.index.supplier_models(d).is_empty() {
            Coverage::Unknown
        } else {
            Coverage::Yes
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, rows: impl Iterator<Item = Coverage>, project: bool) {
        let mut counts = [0usize; 3];
        for c in rows {
            counts[c as usize] += 1;
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong("Has Simulation");
            for (c, title) in [
                (Coverage::Yes, "Yes"),
                (Coverage::No, "No"),
                (Coverage::Unknown, "Unknown"),
            ] {
                let active = self.active == Some(c);
                if ui
                    .selectable_label(
                        active,
                        format!(
                            "{title} ({}){}",
                            counts[c as usize],
                            if active { " ×" } else { "" }
                        ),
                    )
                    .clicked()
                {
                    self.active = (!active).then_some(c);
                }
            }
            let total: usize = counts.iter().sum();
            ui.label(format!(
                "{} of {total}",
                self.active.map_or(total, |c| counts[c as usize])
            ));
        });
        ui.weak(if project {
            "Project results · name matches are unqualified"
        } else {
            "Current page · acquired models only. Supplier coverage unknown."
        });
    }
    pub fn header(&mut self, ui: &mut egui::Ui) {
        let label = if self.column {
            "Project Components         Simulation"
        } else {
            "Project Components"
        };
        let response = ui.add_sized(
            [ui.available_width(), ui.spacing().interact_size.y],
            egui::Label::new(egui::RichText::new(label).strong())
                .halign(egui::Align::Min)
                .sense(Sense::click()),
        );
        response.context_menu(|ui| {
            if ui.button("Select Columns…").clicked() {
                self.draft = Some(self.column);
                self.query.clear();
                ui.close();
            }
        });
        if let Some(mut value) = self.draft {
            let response = crate::desktop::surface::dialog(ui.ctx(), "simulation columns").show(
                ui.ctx(),
                |ui| {
                    ui.strong("Select Columns");
                    sourcing::search_field(ui, &mut self.query, "Search");
                    if "simulation".contains(&self.query.trim().to_lowercase()) {
                        ui.checkbox(&mut value, "Simulation");
                    }
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            self.column = value;
                            self.draft = None;
                        }
                        if ui.button("Cancel").clicked() {
                            self.draft = None;
                        }
                    });
                },
            );
            if response.should_close() {
                self.draft = None;
            }
            if self.draft.is_some() {
                self.draft = Some(value);
            }
        }
    }
    pub fn row(
        &self,
        ui: &mut egui::Ui,
        label: &str,
        selected: bool,
        models: &[&Entry],
    ) -> egui::Response {
        let button = |ui: &mut egui::Ui| {
            ui.add(egui::Button::selectable(selected, label).sense(Sense::click_and_drag()))
        };
        if self.column && ui.available_width() > 245. {
            ui.columns(2, |cols| {
                let r = button(&mut cols[0]);
                if !models.is_empty() {
                    cols[1].label(names(models));
                }
                r
            })
        } else {
            let r = button(ui);
            if self.column && !models.is_empty() {
                ui.label(names(models));
            }
            r
        }
    }
    pub fn details(&self, ui: &mut egui::Ui, models: &[&Entry]) {
        ui.strong("Details");
        if models.is_empty() {
            ui.weak("No simulation model in the current index");
        }
        for e in models {
            ui.label(format!("Simulation · {}", e.title()));
        }
    }
}
fn names(models: &[&Entry]) -> String {
    models
        .iter()
        .map(|e| e.asset.definition.as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join(", ")
}
pub(super) fn indicator(ui: &mut egui::Ui, c: Coverage) {
    match c {
        Coverage::Yes => {
            let (r, response) = ui.allocate_exact_size(Vec2::splat(15.), Sense::hover());
            let line = Stroke::new(1.5, Color32::from_rgb(83, 179, 87));
            let p = ui.painter();
            p.rect_stroke(
                r.shrink2(Vec2::new(4., 1.)),
                0.,
                line,
                egui::StrokeKind::Inside,
            );
            for y in [4., 7.5, 11.] {
                p.hline(r.left()..=r.left() + 4., r.top() + y, line);
                p.hline(r.right() - 4. ..=r.right(), r.top() + y, line);
            }
            response.on_hover_text("Has Simulation · model available in acquired project data");
        }
        Coverage::Unknown => {
            ui.weak("?")
                .on_hover_text("Simulation availability unknown");
        }
        Coverage::No => {
            ui.weak("–").on_hover_text("No simulation model");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eda_engine::simulation::{
        discovery::{Entry, Origin, Tier},
        spice,
    };
    #[test]
    fn supplier_filter_requires_identity_and_ignores_local_names() {
        let mut index = Index::default();
        for tier in [Tier::Local, Tier::Acquired] {
            let asset = spice::discover("a.lib", ".model EXAMPLE D")
                .unwrap()
                .remove(0);
            let device = (tier == Tier::Acquired).then(|| Device::supplier("A", "EXAMPLE", "QFP"));
            index.entries.push(Entry {
                asset,
                origin: Origin {
                    tier,
                    device,
                    path: None,
                    label: "test".into(),
                },
                required: 2,
                terminals: 2,
            });
        }
        let mut f = Filter {
            index: Arc::new(index),
            active: Some(Coverage::Yes),
            ..Default::default()
        };
        assert!(f.allows(f.supplier(&Device::supplier("A", "EXAMPLE", "QFP"))));
        for d in [
            Device::supplier("B", "EXAMPLE", "QFP"),
            Device::supplier("A", "EXAMPLE-A", "QFP"),
            Device::supplier("A", "EXAMPLE", "BGA"),
        ] {
            assert!(!f.allows(f.supplier(&d)));
        }
        f.clear();
        assert!(f.allows(Coverage::Yes) && f.allows(Coverage::Unknown) && f.allows(Coverage::No));
    }

    #[test]
    fn right_click_heading_opens_column_chooser() {
        let ctx = egui::Context::default();
        let mut filter = Filter::default();
        let mut frame = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360., 540.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.style_mut().animation_time = 0.;
                    filter.header(ui);
                },
            );
            out.textures_delta.clear();
            out.shapes
                .into_iter()
                .filter_map(|s| {
                    if let egui::Shape::Text(t) = s.shape {
                        Some((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5))
                    } else {
                        None
                    }
                })
                .collect::<HashMap<_, _>>()
        };
        let header = frame(vec![])["Project Components"];
        let click = |pos, button, pressed| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![
            egui::Event::PointerMoved(header),
            click(header, egui::PointerButton::Secondary, true),
        ]);
        frame(vec![click(header, egui::PointerButton::Secondary, false)]);
        let select = frame(vec![])["Select Columns…"];
        frame(vec![
            egui::Event::PointerMoved(select),
            click(select, egui::PointerButton::Primary, true),
        ]);
        frame(vec![click(select, egui::PointerButton::Primary, false)]);
        let dialog = frame(vec![]);
        assert!(
            dialog.contains_key("Simulation")
                && dialog.contains_key("Cancel")
                && dialog.contains_key("OK")
        );
    }
}
