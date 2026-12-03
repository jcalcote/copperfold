use super::*;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum MatchRule {
    #[default]
    Any,
    Same,
    Different,
}
impl MatchRule {
    fn accepts(self, a: (&str, Option<Id>), b: (&str, Option<Id>)) -> bool {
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
            self.status = "Select one design object first".into();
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
        let (Some(state), Some(revision)) = (&self.state, self.revision) else {
            return;
        };
        let visible = u64::from(self.pick_layer(Layer::TopCopper))
            | (u64::from(self.pick_layer(Layer::BottomCopper)) << 1);
        self.object_list.update(state, revision, self.tab);
        let available = |r: &object_list::Row| {
            r.pickable(self.tab, self.pcb_ui.filter, self.sch_filter, visible)
        };
        let Some(seed) = self
            .object_list
            .rows
            .iter()
            .find(|r| r.id == id && available(r))
        else {
            self.similar.seed = None;
            self.status = "Choose a visible object included in the selection filter".into();
            return;
        };
        let mut applied = None;
        let dialog = egui::Modal::new(egui::Id::unique("similar_objects")).show(ctx, |ui| {
            ui.heading("Find Similar Objects");
            egui::Grid::new("match_fields").show(ui, |ui| {
                for (index, field) in seed.fields.iter().enumerate() {
                    ui.label(*field);
                    ui.label(&seed.values[index]);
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
            let mut matches: Vec<_> = self
                .object_list
                .rows
                .iter()
                .filter(|r| {
                    r.kind == seed.kind
                        && available(r)
                        && (0..3).all(|i| {
                            self.similar.rules[i].accepts(
                                (&seed.values[i], seed.references[i]),
                                (&r.values[i], r.references[i]),
                            )
                        })
                })
                .map(|r| r.id)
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
