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
    scope: usize,
    project: Option<Vec<(Tab, object_list::Row)>>,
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
pub(super) struct Results {
    pub tabs: Vec<Tab>,
    hits: Vec<(Tab, Id, Point, String)>,
    revision: ProjectRevision,
}
impl DesktopApp {
    pub(super) fn similar_messages(&mut self, ui: &mut egui::Ui) {
        let Some(results) = &self.documents.similar[usize::from(self.tab == Tab::Pcb)] else {
            return;
        };
        if self.revision != Some(results.revision) {
            ui.weak("Design changed · repeat Find Similar Objects");
            return;
        }
        ui.strong(query_panel::match_count(results.hits.len()));
        let mut target = None;
        egui::ScrollArea::vertical()
            .id_salt("matching objects")
            .max_height(122.)
            .show(ui, |ui| {
                for (tab, id, p, name) in &results.hits {
                    if ui.link(name).clicked() {
                        target = Some((*tab, *id, *p))
                    }
                }
            });
        if let Some((tab, id, p)) = target {
            self.follow_similar(tab, id, p)
        }
    }
    fn follow_similar(&mut self, tab: Tab, id: Id, p: Point) {
        if !self.can_activate() {
            return;
        }
        self.select_tab(tab);
        if self.tab != tab {
            return;
        }
        self.documents.hierarchy.compiled = None;
        self.refresh_selection();
        if !self.targets_allowed(std::iter::once(id)) {
            self.status = "Result unavailable under the current selection filter".into();
            return;
        }
        self.selection.replace(Some(id));
        self.focused = Some((tab, p));
        self.jump_marker = self.focused;
    }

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
    fn apply_similar(&mut self, results: Results, search: Search, opts: query_panel::Options) {
        let Results {
            mut tabs,
            mut hits,
            revision,
        } = results;
        let editor = usize::from(self.tab == Tab::Pcb);
        let mut current = vec![];
        let mut previous = self.documents.similar[editor].take();
        if opts.clear {
            if let Some(previous) = previous.take() {
                self.documents
                    .filters
                    .retain(|t, f| !previous.tabs.contains(t) || f.search.is_none());
                for (tab, id, _, _) in previous.hits {
                    if tab != self.tab
                        && let Some(ids) = self.documents.selections.get_mut(&tab)
                    {
                        ids.retain(|v| *v != id);
                    }
                }
            }
        } else if let Some(p) = &previous
            && p.revision == revision
        {
            let mut seen = hits
                .iter()
                .map(|(t, id, ..)| (*t, *id))
                .collect::<HashSet<_>>();
            hits.extend(
                p.hits
                    .iter()
                    .filter(|(t, id, ..)| seen.insert((*t, *id)))
                    .cloned(),
            );
        }
        let mut current_search = vec![];
        for &tab in &tabs {
            let ids: Vec<_> = hits.iter().filter(|v| v.0 == tab).map(|v| v.1).collect();
            let mut searches = if opts.clear {
                vec![]
            } else {
                self.documents
                    .filters
                    .get(&tab)
                    .and_then(|f| f.search.clone())
                    .unwrap_or_default()
            };
            searches.push(search.clone());
            if tab == self.tab {
                current_search = searches;
                current = ids;
                continue;
            }
            let selection = self.documents.selections.entry(tab).or_default();
            if opts.clear {
                selection.clear()
            }
            if opts.select {
                selection.extend(&ids);
                selection.sort_unstable();
                selection.dedup();
            }
            self.documents.filters.insert(
                tab,
                query_panel::Applied::similar(ids, revision, opts.display, searches),
            );
        }
        self.apply_results(current, opts, None, None);
        let domain = if self.tab == Tab::Pcb {
            "PCB"
        } else {
            "Schematic"
        };
        self.status = format!("{domain} search · {}", query_panel::match_count(hits.len()));
        if let Some(previous) = previous {
            for t in previous.tabs {
                if !tabs.contains(&t) {
                    tabs.push(t)
                }
            }
        }
        let multiple = tabs.len() > 1;
        self.documents.similar[editor] = Some(Results {
            tabs,
            hits,
            revision,
        });
        if multiple {
            self.reveal(PanelTab::Messages);
        }

        if let Some(f) = self.documents.filters.get_mut(&self.tab) {
            f.search = Some(current_search);
        }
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
        let root = &self.client.record.manifest_path;
        let owner = root.file_name().unwrap_or_default().to_string_lossy();
        let mut tabs = vec![self.tab];
        if self.tab.is_schematic()
            && let Some(full) = &self.documents.full_schematic
        {
            if self.similar.project.is_none() {
                self.similar.project = Some(
                    object_list::sheet_objects(state, full)
                        .into_iter()
                        .map(|row| (self.tab_for_object(row.id), row))
                        .collect(),
                )
            }
            tabs.extend(
                full.sheets
                    .iter()
                    .map(|p| p.file.map_or(Tab::Schematic, |f| Tab::Child(f.0)))
                    .filter(|t| *t != self.tab),
            )
        }
        let names = tabs
            .iter()
            .map(|&t| (t, self.document_name(t)))
            .collect::<HashMap<_, _>>();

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
        let mut follow = None;
        let dialog = surface::dialog(ctx, "similar_objects").show(ctx, |ui| {
            ui.set_height((ctx.content_rect().height() - 110.).clamp(110., 430.));
            surface::title(ui, "Find Similar Objects", surface::Size::Review);

            egui::ScrollArea::both().show(ui, |ui| {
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
                            egui::TextEdit::singleline(&mut search.values[index])
                                .desired_width(125.),
                        );
                        egui::ComboBox::from_id_salt(("match", index))
                            .selected_text(search.rules[index].title())
                            .show_ui(ui, |ui| {
                                for rule in [MatchRule::Any, MatchRule::Same, MatchRule::Different]
                                {
                                    ui.selectable_value(
                                        &mut search.rules[index],
                                        rule,
                                        rule.title(),
                                    );
                                }
                            });
                        ui.end_row();
                    }
                });
                if self.tab.is_schematic() {
                    let scopes = ["Current Document", "Open Documents", "Project Documents"];
                    egui::ComboBox::from_label("Scope")
                        .selected_text(scopes[self.similar.scope])
                        .show_ui(ui, |ui| {
                            for (i, label) in scopes.iter().enumerate() {
                                ui.selectable_value(&mut self.similar.scope, i, *label);
                            }
                        });
                    tabs.retain(|t| {
                        *t == self.tab
                            || self.similar.scope == 2
                            || (self.similar.scope == 1 && self.documents.tabs.contains(t))
                    });
                } else {
                    ui.label("Current PCB Document");
                }
                let mut matches = vec![];
                let mut add = |tab: Tab, r: &object_list::Row| {
                    if tabs.contains(&tab) && available(r) && search.matches(r) {
                        let label = format!("{} · {} · {}", owner, names[&tab], r.name);
                        matches.push((tab, r.id, r.at, label));
                    }
                };
                if let Some(project) = &self.similar.project {
                    for (tab, r) in project {
                        add(*tab, r)
                    }
                } else {
                    for r in &self.object_list.rows {
                        add(self.tab, r)
                    }
                }
                ui.label(query_panel::match_count(matches.len()));
                egui::ScrollArea::vertical()
                    .id_salt("hits")
                    .max_height(125.)
                    .show(ui, |ui| {
                        for (tab, id, position, label) in &matches {
                            if ui
                                .link(label)
                                .on_hover_text(format!(
                                    "{} · {} × {} mm",
                                    root.display(),
                                    selection::width_mm(position.x),
                                    selection::width_mm(position.y)
                                ))
                                .clicked()
                            {
                                follow = Some((*tab, *id, *position));
                            }
                        }
                    });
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
        });
        if let Some((tab, id, p)) = follow {
            self.similar = Default::default();
            self.follow_similar(tab, id, p);
        } else if let Some((hits, close)) = applied {
            let search = search.clone();
            let opts = *opts;
            self.apply_similar(
                Results {
                    tabs,
                    hits,
                    revision,
                },
                search,
                opts,
            );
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

#[test]
fn board_search_never_reuses_or_clears_schematic_matches() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("routed.edaproj");
    let state = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    eda_format::project_io::save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    app.preferences = Default::default();
    let revision = app.revision.unwrap();
    let schematic_id = state.schematic.components[0].id;
    let board_id = state.pcb.components[0].id;
    let apply = |app: &mut DesktopApp, tab, id, clear| {
        app.select_tab(tab);
        assert_eq!(app.tab, tab);
        let search = Search {
            kind: "Component",
            reference: Default::default(),
            values: Default::default(),
            references: Default::default(),
            rules: [MatchRule::Any; 3],
        };
        let results = Results {
            tabs: vec![tab],
            hits: vec![(tab, id, Point::default(), String::new())],
            revision,
        };
        app.apply_similar(
            results,
            search,
            query_panel::Options {
                select: true,
                clear,
                display: query_panel::Display::Mask,
                ..Default::default()
            },
        );
    };
    apply(&mut app, Tab::Schematic, schematic_id, true);
    assert!(app.status.starts_with("Schematic search · "));
    for clear in [false, true] {
        apply(&mut app, Tab::Pcb, board_id, clear);
        assert!(app.status.starts_with("PCB search · "));
        let pcb = app.documents.similar[1].as_ref().unwrap();
        assert_eq!(pcb.tabs, [Tab::Pcb]);
        assert_eq!(pcb.hits.len(), 1);
        assert_eq!(pcb.hits[0].1, board_id);
        assert_eq!(app.documents.filters[&Tab::Schematic].ids, [schematic_id]);
        assert_eq!(app.documents.selections[&Tab::Schematic], [schematic_id]);
    }
    app.clear_filter();
    assert!(app.documents.similar[1].is_none());
    assert!(app.documents.similar[0].is_some());
    app.select_tab(Tab::Schematic);
    assert_eq!(app.selection.single(), Some(schematic_id));
    assert!(app.documents.filters.contains_key(&Tab::Schematic));
}
