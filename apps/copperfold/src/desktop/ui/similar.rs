use super::*;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum MatchRule {
    #[default]
    Any,
    Same,
    Different,
}
impl MatchRule {
    fn accepts(self, a: &str, b: &str) -> bool {
        match self {
            Self::Any => true,
            Self::Same => a == b,
            Self::Different => a != b,
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::Same => "Same",
            Self::Different => "Different",
        }
    }
}

#[derive(Default)]
pub(super) struct Similar {
    pub(super) seed: Option<Id>,
    rules: [MatchRule; 3],
}
impl DesktopApp {
    pub(super) fn begin_similar(&mut self) {
        let Some(id) = self.selection.single() else {
            self.status = "Select one schematic component or PCB track first".into();
            return;
        };
        self.similar = Similar {
            seed: Some(id),
            ..Default::default()
        };
    }
    pub(super) fn similar_dialog(&mut self, ctx: &egui::Context) {
        let Some(id) = self.similar.seed else {
            return;
        };
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let (fields, rows): ([&str; 3], Vec<(Id, [String; 3])>) =
            if self.tab == Tab::Schematic && self.sch_filter.components {
                (
                    ["Symbol", "Value", "Footprint"],
                    state
                        .schematic
                        .components
                        .iter()
                        .map(|c| {
                            (
                                c.id,
                                [
                                    c.symbol_id.to_string(),
                                    c.value.clone(),
                                    c.footprint_id.map_or_else(String::new, |v| v.to_string()),
                                ],
                            )
                        })
                        .collect(),
                )
            } else if self.tab == Tab::Pcb && self.pcb_ui.filter.tracks {
                (
                    ["Layer", "Net", "Width (mm)"],
                    state
                        .pcb
                        .tracks
                        .iter()
                        .filter(|t| self.pick_layer(t.layer))
                        .map(|t| {
                            (
                                t.id,
                                [
                                    layer_name(t.layer).to_owned(),
                                    t.net_id.to_string(),
                                    selection::width_mm(t.width),
                                ],
                            )
                        })
                        .collect(),
                )
            } else {
                self.similar.seed = None;
                self.status = "The selection filter excludes this object type".into();
                return;
            };
        let Some((_, seed)) = rows.iter().find(|(object, _)| *object == id) else {
            self.similar.seed = None;
            self.status = "Choose a visible PCB track or schematic component".into();
            return;
        };
        let mut applied = None;
        let dialog = egui::Modal::new(egui::Id::unique("similar_objects")).show(ctx, |ui| {
            ui.heading("Find Similar Objects");
            egui::Grid::new("match_fields").show(ui, |ui| {
                for (index, field) in fields.iter().enumerate() {
                    ui.label(*field);
                    let value = &seed[index];
                    let name = match *field {
                        "Symbol" => state
                            .symbols
                            .symbols
                            .iter()
                            .find(|s| s.id.to_string() == *value)
                            .map(|s| s.name.as_str()),
                        "Footprint" => state
                            .footprints
                            .footprints
                            .iter()
                            .find(|s| s.id.to_string() == *value)
                            .map(|s| s.name.as_str()),
                        "Net" => state
                            .pcb
                            .nets
                            .iter()
                            .find(|s| s.id.to_string() == *value)
                            .map(|s| s.name.as_str()),
                        _ => None,
                    };
                    ui.label(name.unwrap_or(value));
                    egui::ComboBox::from_id_salt(("match", index))
                        .selected_text(self.similar.rules[index].title())
                        .show_ui(ui, |ui| {
                            for rule in [MatchRule::Any, MatchRule::Same, MatchRule::Different] {
                                ui.selectable_value(
                                    &mut self.similar.rules[index],
                                    rule,
                                    rule.title(),
                                );
                            }
                        });
                    ui.end_row();
                }
            });
            let mut matches: Vec<_> = rows
                .iter()
                .filter(|(_, values)| {
                    (0..3).all(|i| self.similar.rules[i].accepts(&seed[i], &values[i]))
                })
                .map(|(id, _)| *id)
                .collect();
            ui.label(format!("{} matching objects", matches.len()));
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!matches.is_empty(), egui::Button::new("Select Matches"))
                    .clicked()
                {
                    matches.sort_unstable();
                    applied = Some(matches);
                }
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        if let Some(ids) = applied {
            self.selection.replace(None);
            self.selection.ids = ids;
            self.similar.seed = None;
            self.reveal(PanelTab::Properties);
        } else if dialog.should_close() {
            self.similar.seed = None;
        }
    }
}
