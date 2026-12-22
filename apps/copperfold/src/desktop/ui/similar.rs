use super::*;
use crate::desktop::surface;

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
    pub picking: bool,
    search: Option<Search>,
    options: query_panel::Options,
    properties: bool,
    revision: Option<ProjectRevision>,
}
#[derive(Clone)]
pub(super) struct Search {
    kind: &'static str,
    reference: [String; 3],
    references: [Option<Id>; 3],
    values: [String; 3],
    rules: [MatchRule; 3],
}
impl Search {
    pub(super) fn matches(&self, r: &object_list::Row) -> bool {
        self.kind == r.kind
            && (0..3).all(|i| {
                let rule = self.rules[i];
                if self.reference[i] == self.values[i] {
                    rule.accepts(
                        (&self.reference[i], self.references[i]),
                        (&r.values[i], r.references[i]),
                    )
                } else {
                    rule == MatchRule::Any
                        || (rule == MatchRule::Same)
                            == eda_engine::filter::like(&r.values[i], &self.values[i])
                }
            })
    }
}
impl DesktopApp {
    pub(super) fn begin_similar(&mut self) {
        if self.tool != Tool::Select {
            self.bar_tool(Tool::Select);
        }
        self.similar = Similar {
            picking: true,
            ..Default::default()
        };
        self.status =
            "Find Similar Objects · click reference or Enter for selected · Esc cancels".into();
    }
    pub(super) fn similar_reference(&mut self, id: Id) {
        self.status = "Find Similar Objects · edit criteria, Apply to preview".into();
        self.similar = Similar {
            seed: Some(id),
            properties: true,
            revision: self.revision,
            options: query_panel::Options {
                select: true,
                clear: true,
                ..Default::default()
            },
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
        if Some(revision) != self.similar.revision {
            self.similar = Default::default();
            self.status = "Design changed · choose reference again".into();
            return;
        }
        let visible = self.pick_mask();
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
        let search = self.similar.search.get_or_insert_with(|| Search {
            kind: seed.kind,
            reference: seed.values.clone(),
            references: seed.references,
            values: seed.values.clone(),
            rules: Default::default(),
        });
        let opts = &mut self.similar.options;
        let mut applied = None;
        let dialog = surface::dialog(ctx, "similar_objects").show(ctx, |ui| {
            surface::title(ui, "Find Similar Objects", surface::Size::Review);
            ui.label(format!("{} · {} · same kind", seed.kind, seed.name));
            egui::Grid::new("match_fields").show(ui, |ui| {
                for title in ["Property", "Reference", "Search (* ?)", "Rule"] {
                    ui.strong(title);
                }
                ui.end_row();
                for (index, field) in seed.fields.iter().enumerate() {
                    ui.label(*field);
                    ui.label(&seed.values[index]);
                    ui.add(
                        egui::TextEdit::singleline(&mut search.values[index]).desired_width(125.),
                    );
                    egui::ComboBox::from_id_salt(("match", index))
                        .selected_text(search.rules[index].title())
                        .show_ui(ui, |ui| {
                            for rule in [MatchRule::Any, MatchRule::Same, MatchRule::Different] {
                                ui.selectable_value(&mut search.rules[index], rule, rule.title());
                            }
                        });
                    ui.end_row();
                }
            });
            let matches: Vec<_> = self
                .object_list
                .rows
                .iter()
                .filter(|r| available(r) && search.matches(r))
                .map(|r| r.id)
                .collect();
            ui.label(query_panel::match_count(matches.len()));
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut opts.select, "Select Matches");
                ui.checkbox(&mut opts.clear, "Clear Existing");
                ui.checkbox(&mut opts.zoom, "Zoom");
                ui.checkbox(&mut self.similar.properties, "Open Properties");
                opts.display.controls(ui, self.tab == Tab::Pcb);
            });
            ui.horizontal(|ui| {
                if ui.button("Apply").clicked() {
                    applied = Some((matches, false));
                } else if ui.button("OK").clicked() {
                    applied = Some((matches, true));
                }
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        if let Some((ids, close)) = applied {
            let search = search.clone();
            let opts = *opts;
            self.apply_results(ids, opts, None, None);
            if let Some(f) = self.documents.filters.get_mut(&self.tab) {
                f.search = Some(search);
            }
            if self.similar.properties {
                self.reveal(PanelTab::Properties);
            }
            if close {
                self.similar = Default::default();
            }
        } else if dialog.should_close() {
            self.similar = Default::default();
        }
    }
}

#[test]
fn selection_similarity_distinguishes_identity_from_edited_wildcards() {
    let mut list = object_list::ObjectList::default();
    let s = eda_engine::fixture::power_io();
    let rev = ProjectRevision::new_session();
    list.update(&s, rev, Tab::Schematic);
    let row = list
        .rows
        .iter_mut()
        .find(|r| r.kind == "Component")
        .unwrap();
    let mut search = Search {
        kind: row.kind,
        reference: row.values.clone(),
        references: row.references,
        values: row.values.clone(),
        rules: [MatchRule::Same, MatchRule::Any, MatchRule::Any],
    };
    assert!(search.matches(row));
    row.references[0] = None;
    assert!(!search.matches(row));
    search.values[0] = "?*".into();
    assert!(search.matches(row));
    search.rules[0] = MatchRule::Different;
    assert!(!search.matches(row));
}
