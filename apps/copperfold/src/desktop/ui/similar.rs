use super::*;
mod criteria;
use crate::desktop::surface;
pub(super) use criteria::Criteria;
use eda_engine::filter::{self, Query};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum MatchRule {
    #[default]
    Any,
    Same,
    Different,
}
impl MatchRule {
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
    criteria: Option<Criteria>,
    create: bool,
    rows: HashMap<(Tab, Id), filter::Row>,
    scope: usize,
    project: Option<Vec<(Tab, object_list::Row)>>,
    options: query_panel::Options,
    properties: bool,
    revision: Option<ProjectRevision>,
}
#[derive(Clone)]
pub(super) struct Search {
    pub expression: String,
    pub selected: HashSet<Id>,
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
        self.refresh_selection();
        if !self.targets_allowed(std::iter::once(id))
            || self
                .object_list
                .rows
                .iter()
                .find(|r| r.id == id)
                .is_none_or(|r| r.kind == "Polygon" && r.layers & self.layer.bit() == 0)
        {
            self.status = "Choose an eligible reference · polygons require the active layer".into();
            return;
        }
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
        let mut latest = HashMap::<Tab, Vec<Id>>::new();
        for &(tab, id, ..) in &hits {
            latest.entry(tab).or_default().push(id)
        }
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
        let mut retained = vec![];
        let mut retained_hits = vec![];
        for &tab in &tabs {
            if tab != self.tab && !self.documents.tabs.contains(&tab) {
                continue;
            }
            let mut ids: Vec<_> = hits.iter().filter(|v| v.0 == tab).map(|v| v.1).collect();
            let mut searches = if opts.clear {
                vec![]
            } else {
                self.documents
                    .filters
                    .get(&tab)
                    .and_then(|f| f.search.clone())
                    .unwrap_or_default()
            };
            // Keep explicitly retained items distinct from the new predicate.
            let mut prior = vec![];
            if !opts.clear {
                if let Some(old) = self.documents.filters.get(&tab) {
                    if old.revision_current(revision) && old.search.is_none() {
                        prior.extend(&old.ids)
                    }
                    prior.extend(&old.retained);
                }
                let selected = if tab == self.tab {
                    Some(&self.selection.ids)
                } else {
                    self.documents.selections.get(&tab)
                };
                let previous_search = self
                    .documents
                    .filters
                    .get(&tab)
                    .filter(|f| f.search.is_some() && f.revision_current(revision));
                if let Some(selected) = selected {
                    // An earlier predicate is re-evaluated after edits. Avoid
                    // pinning its own hits as unrelated retained selections.
                    prior.extend(
                        selected
                            .iter()
                            .copied()
                            .filter(|id| previous_search.is_none_or(|f| !f.ids.contains(id))),
                    );
                }
                prior.sort_unstable();
                prior.dedup();
                // Results may predate a revision refresh. Carry the refreshed
                // hits into this union without making them permanent selections.
                let refreshed = previous_search.into_iter().flat_map(|f| &f.ids);
                let mut existing = ids.iter().copied().collect::<HashSet<_>>();
                for id in prior.iter().chain(refreshed) {
                    if existing.insert(*id) {
                        let row = if let Some(project) = &self.similar.project {
                            project
                                .iter()
                                .find(|(t, r)| *t == tab && r.id == *id)
                                .map(|(_, r)| r)
                        } else {
                            self.object_list.rows.iter().find(|r| r.id == *id)
                        };
                        if let Some(r) = row {
                            ids.push(*id);
                            retained_hits.push((
                                tab,
                                *id,
                                r.at,
                                format!("{} · {} · retained", self.document_name(tab), r.name),
                            ))
                        }
                    }
                }
            }
            searches.retain(|s| {
                s.expression != search.expression
                    || (search.expression.contains("Selected") && s.selected != search.selected)
            });
            searches.push(search.clone());
            if tab == self.tab {
                current_search = searches;
                retained = prior;
                current = ids;
                continue;
            }
            ids.sort_unstable();
            ids.dedup();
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
                query_panel::Applied::similar(ids, revision, opts.display, searches, prior),
            );
        }
        hits.extend(retained_hits);
        self.apply_results(current, opts, None, None);
        let domain = if self.tab == Tab::Pcb {
            "PCB"
        } else {
            "Schematic"
        };
        for t in &tabs {
            if let Some(f) = self.documents.filters.get_mut(t) {
                f.latest = latest.remove(t).unwrap_or_default()
            }
        }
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
            f.retained = retained;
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
            );
            let mut seen = HashSet::new();
            tabs.retain(|t| seen.insert(*t));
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
        let seed_title = format!("{} · {}", seed.kind, seed.name);
        let mut selected = self.selection.ids.iter().copied().collect::<HashSet<_>>();
        for t in tabs.iter().filter(|&&t| t != self.tab) {
            if let Some(ids) = self.documents.selections.get(t) {
                selected.extend(ids)
            }
        }
        if self.similar.rows.is_empty() {
            for &tab in &tabs {
                let Some(doc) = self.document_id(tab) else {
                    continue;
                };
                let sch = self
                    .documents
                    .full_schematic
                    .as_ref()
                    .unwrap_or(&state.schematic);
                if let Err(e) = filter::visit(state, sch, doc, Some(&selected), |id, row| {
                    self.similar.rows.insert((tab, id), row);
                }) {
                    self.status = e;
                    self.similar = Default::default();
                    return;
                }
            }
        }
        let rows = &mut self.similar.rows;
        for ((_, id), r) in rows.iter_mut() {
            if let Some((_, v)) = r.fields.iter_mut().find(|(k, _)| *k == "Selected") {
                *v = filter::Value::Bool(selected.contains(id))
            }
        }
        let Some(seed) = rows.get(&(self.tab, id)) else {
            self.similar = Default::default();
            return;
        };
        let criteria = self
            .similar
            .criteria
            .get_or_insert_with(|| Criteria::new(seed, rows.values()));
        let opts = &mut self.similar.options;
        let mut applied = None;
        let mut follow = None;
        let previous = self.documents.similar[usize::from(self.tab == Tab::Pcb)]
            .as_ref()
            .filter(|p| p.revision == revision)
            .map(|p| p.hits.len());
        let dialog = surface::dialog(ctx, "similar_objects").show(ctx, |ui| {
            let bounds = surface::title(ui, "Find Similar Objects", surface::Size::Review);
            let mut matches = vec![];
            let mut valid = None;
            egui::ScrollArea::vertical()
                .max_height((bounds.y - 91.).max(110.))
                .show(ui, |ui| {
                    ui.weak(&seed_title);
                    criteria.show(ui);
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
                    if self.similar.scope == 2 {
                        ui.weak("Closed sheets are review only. Filter uses open project sheets.");
                    }
                    let expr = match criteria.expression() {
                        Ok(expr) => expr,
                        Err(e) => {
                            ui.colored_label(ui.visuals().error_fg_color, e);
                            return;
                        }
                    };
                    let query = Query::parse(&expr, true).expect("validated");
                    ui.monospace(&expr);
                    if expr.contains("Selected") {
                        ui.weak("Selected uses the selection before each Apply.");
                    }
                    valid = Some(expr);
                    let mut add = |tab: Tab, r: &object_list::Row| {
                        if tabs.contains(&tab)
                            && available(r)
                            && !self.object_list.excluded.contains(&r.id)
                            && rows
                                .get(&(tab, r.id))
                                .is_some_and(|r| query.matches(r, state.manifest.exact_names()))
                        {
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
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(query_panel::match_count(matches.len()));
                        if let Some(n) = previous {
                            ui.weak(format!("Applied total · {n}"));
                        }
                    });
                    egui::ScrollArea::vertical()
                        .id_salt("hits")
                        .max_height(78.)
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
                        ui.checkbox(&mut self.similar.create, "Create Expression");
                        ui.checkbox(&mut self.similar.properties, "Open Properties");
                        opts.display.controls(ui, self.tab == Tab::Pcb);
                    });
                });
            ui.separator();
            ui.horizontal(|ui| {
                let apply = ui
                    .add_enabled(valid.is_some(), egui::Button::new("Apply"))
                    .clicked();
                let ok = ui
                    .add_enabled(valid.is_some(), egui::Button::new("OK"))
                    .clicked();
                if (apply || ok)
                    && let Some(expression) = valid
                {
                    applied = Some((
                        matches,
                        ok,
                        Search {
                            expression,
                            selected,
                        },
                    ));
                }
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        if let Some((tab, id, p)) = follow {
            self.similar = Default::default();
            self.follow_similar(tab, id, p);
        } else if let Some((hits, close, search)) = applied {
            let expression = search.expression.clone();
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
            if self.similar.create {
                let pcb = self.tab == Tab::Pcb;
                self.queries[usize::from(pcb)].transfer(expression, opts, self.similar.scope);
                self.reveal(if pcb {
                    PanelTab::PcbFilter
                } else {
                    PanelTab::SchFilter
                });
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
            expression: "All".into(),
            selected: HashSet::new(),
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

#[test]
fn accumulated_matches_and_latest_criteria_are_distinct() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    let state = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    eda_format::project_io::save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    let doc = state.schematic.id;
    let tab = Tab::Schematic;
    let revision = app.revision.unwrap();
    app.object_list.update(&state, revision, tab);
    let d = filter::matching(&state, doc, "Designator = 'D1'").unwrap();
    app.selection.regroup(d.clone());
    app.documents
        .filters
        .insert(tab, query_panel::Applied::memory(d, revision, false));
    let mut union =
        filter::matching(&state, doc, "Designator Like 'C*' Or Designator = 'D1'").unwrap();
    union.sort_unstable();
    for (expression, n, refresh) in [
        ("Designator Like 'C*'", 3, false),
        ("Designator Like 'C*'", 3, false),
        ("Designator = 'C2'", 1, false),
        ("Designator = 'C2'", 1, true),
    ] {
        if refresh {
            app.revision = app.revision.map(ProjectRevision::next);
            app.refresh_selection();
        }
        let revision = app.revision.unwrap();
        let latest = filter::matching(&state, doc, expression).unwrap();
        let selected = app.selection.ids.iter().copied().collect();
        let hits = latest
            .iter()
            .map(|&id| (tab, id, Point::default(), String::new()))
            .collect();
        app.apply_similar(
            Results {
                tabs: vec![tab],
                hits,
                revision,
            },
            Search {
                expression: expression.into(),
                selected,
            },
            query_panel::Options {
                select: true,
                clear: false,
                display: query_panel::Display::Mask,
                ..Default::default()
            },
        );
        assert_eq!(app.selection.ids, union);
        let f = &app.documents.filters[&tab];
        assert_eq!(f.ids, union);
        assert_eq!(f.latest, latest);
        assert_eq!(
            f.summary(app.selection.ids.len()),
            format!("{n} matching · 4 accumulated · 4 selected")
        );
    }
    app.revision = app.revision.map(ProjectRevision::next);
    app.refresh_selection();
    let expr = "Designator = 'C2'";
    let f = &app.documents.filters[&tab];
    assert_eq!(f.ids, union);
    assert_eq!(app.selection.ids, union);
    assert_eq!(f.latest, filter::matching(&state, doc, expr).unwrap());
    app.queries[0].transfer(expr.into(), Default::default(), 0);
    assert!(app.inspect_query(true));
    assert_eq!(app.documents.filters[&tab].ids, union);
    app.selection.replace(None);
    assert!(app.inspect_query(false));
    assert_eq!(app.selection.ids, union);
    assert_eq!(
        app.documents.filters[&tab].summary(4),
        "1 matching · 4 accumulated · 4 selected"
    );
}
