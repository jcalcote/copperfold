use super::*;
use eda_engine::channels;
use eda_engine::connectivity::{CompiledNet, compile};

struct DocumentRow<'a> {
    page: &'a eda_model::schematic::Sheet,
    depth: usize,
    channel: Option<Id>,
    name: Option<String>,
}

fn document_rows(full: &eda_model::Schematic, tree: bool) -> Vec<DocumentRow<'_>> {
    let mut pages = Vec::new();
    let mut views = HashMap::new();
    let mut stack = Vec::new();
    for page in &full.sheets {
        let choices = channels::views(full, page.id);
        if choices.is_empty() {
            stack.push((page, 0, None));
        } else if choices.len() > 1 {
            views.insert(page.id, choices);
        }
    }
    while let Some((page, depth, instance)) = stack.pop() {
        let choices = views.get(&page.id);
        let channel = instance.filter(|_| choices.is_some());
        let name = channel.and_then(|id| choices?.iter().find(|v| v.0 == id).map(|v| v.1.clone()));
        pages.push(DocumentRow {
            page,
            depth,
            channel,
            name,
        });
        if !tree && let Some(choices) = choices {
            pages.extend(choices.iter().map(|(id, name)| DocumentRow {
                page,
                depth: 1,
                channel: Some(*id),
                name: Some(name.clone()),
            }));
        }
        let scope = channels::drawing_scope(full, channel);
        for symbol in page
            .symbols
            .iter()
            .rev()
            .filter(|s| tree || s.channel.is_none())
        {
            if let Some(child) = full.sheets.iter().find(|p| p.id == symbol.child) {
                let tab =
                    tree.then(|| scope.map_or(symbol.id, |id| channels::scoped(id, symbol.id)));
                stack.push((child, if tree { depth + 1 } else { 0 }, tab));
            }
        }
    }
    pages
}

#[derive(Default)]
pub(super) struct NetNavigator {
    revision: Option<ProjectRevision>,
    nets: Vec<CompiledNet>,
    selected: Option<Id>,
    trace: HashSet<Id>,
    traced_selection: Vec<Id>,
    scope: u8,
    pub(super) page: Option<Id>,
    pub(super) channel: Option<Id>,
    // Compiled drawing ID -> source ID, sheet and compiled tab.
    drawings: HashMap<Id, (Id, Id, Option<Id>)>,
    parts: HashMap<Id, (Id, Option<Id>, String)>,
    pub(super) interactive: bool,
}
impl NetNavigator {
    fn update(
        &mut self,
        state: &ProjectState,
        full: Option<&eda_model::Schematic>,
        revision: Option<ProjectRevision>,
    ) {
        if self.revision != revision {
            let source = full.unwrap_or(&state.schematic);
            self.drawings.clear();
            self.parts.clear();
            for page in &source.sheets {
                let views = channels::views(source, page.id);
                let tabs = if views.len() > 1 {
                    views.into_iter().map(|v| Some(v.0)).collect()
                } else {
                    vec![None]
                };
                for tab in tabs {
                    let scope = channels::drawing_scope(source, tab);
                    let ids = source
                        .wires
                        .iter()
                        .filter(|w| w.sheet_id == page.id)
                        .map(|w| w.id)
                        .chain(page.buses.iter().map(|b| b.id))
                        .chain(
                            source
                                .labels
                                .iter()
                                .filter(|l| l.sheet_id == page.id)
                                .map(|l| l.id),
                        )
                        .chain(
                            source
                                .junctions
                                .iter()
                                .filter(|j| j.sheet_id == page.id)
                                .map(|j| j.id),
                        )
                        .chain(
                            page.ports
                                .iter()
                                .chain(page.symbols.iter().flat_map(|s| &s.entries))
                                .map(|t| t.id),
                        );
                    for id in ids {
                        self.drawings.insert(
                            scope.map_or(id, |i| channels::scoped(i, id)),
                            (id, page.id, tab),
                        );
                    }
                }
            }
            for (part, package, tab, name) in channels::physical_occurrences(source) {
                let id = if part.physical_id() == package {
                    part.id
                } else {
                    channels::scoped(tab.unwrap(), part.id)
                };
                self.parts.insert(id, (part.id, tab, name));
            }
            if let Some(page) = self.page
                && (!source.sheets.iter().any(|p| p.id == page)
                    || self.channel.is_some_and(|id| {
                        !source.repeated(page)
                            || !channels::views(source, page).iter().any(|v| v.0 == id)
                    }))
            {
                self.page = None;
                self.channel = None;
                self.selected = None;
            }
            self.nets = if let Some(full) = full {
                let mut project = state.clone();
                project.schematic = full.clone();
                compile(&project)
            } else {
                compile(state)
            };
            self.nets
                .sort_by_cached_key(|net| net.names.first().cloned());
            self.revision = revision;
        }
    }
}
impl DesktopApp {
    // Explicit hierarchy navigation follows the occurrence even without
    // Interactive Navigation. Keep broad document browsing independent.
    pub(super) fn set_hierarchy_channel(&mut self, channel: Option<Id>) {
        self.documents.hierarchy.compiled = channel;
        if self.sch_nets.page.is_none() || self.sch_nets.scope == 1 {
            return;
        }
        self.sch_nets.page = self
            .state
            .as_ref()
            .and_then(|s| s.schematic.sheets.first())
            .map(|p| p.id);
        self.sch_nets.channel = channel;
        self.sch_nets.selected = None;
    }

    fn compiled_drawing(&self, id: Id) -> Id {
        self.documents
            .full_schematic
            .as_ref()
            .and_then(|s| channels::drawing_scope(s, self.documents.hierarchy.compiled))
            .map_or(id, |i| channels::scoped(i, id))
    }
    fn net_selection(&self, net: &CompiledNet) -> Vec<Id> {
        self.drawing_selection(net.drawing_ids.iter())
    }
    fn drawing_selection<'a>(&self, ids: impl Iterator<Item = &'a Id>) -> Vec<Id> {
        let tab = self.documents.hierarchy.compiled;
        ids.filter_map(|id| {
            let &(source, _, channel) = self.sch_nets.drawings.get(id)?;
            (tab == channel || (tab.is_none() && source == *id)).then_some(source)
        })
        .collect()
    }
    // Keep physical IDs through document switches. Never store a compiled
    // channel's transient selection as a selection on the shared source.
    pub(super) fn release_trace(&mut self, keep: bool) {
        if self.sch_nets.trace.is_empty() {
            return;
        }
        if self.selection.ids == self.sch_nets.traced_selection {
            self.selection.replace(None);
        } else {
            self.sch_nets.trace.clear();
        }
        self.sch_nets.traced_selection.clear();
        if !keep {
            self.sch_nets.trace.clear();
        }
    }
    pub(super) fn show_trace(&mut self) {
        if self.sch_nets.trace.is_empty() || !self.tab.is_schematic() {
            return;
        }
        let mut ids = self.drawing_selection(self.sch_nets.trace.iter());
        if let Some(active) = &self.state {
            selection::retain_present(&mut ids, active, self.tab);
        }
        self.selection.replace(None);
        self.selection.ids = ids;
        self.refresh_selection();
        self.sch_nets
            .traced_selection
            .clone_from(&self.selection.ids);
    }
    pub(super) fn physical_connection(&mut self) {
        let Some(id) = self
            .selection
            .single()
            .filter(|_| self.whole_schematic_selection())
        else {
            self.status =
                "Select one whole wire, ordinary label or junction on an editable sheet".into();
            return;
        };
        let Some(s) = &self.state else { return };
        let ids = eda_engine::connectivity::connected_drawing(s, id);
        if !ids.contains(&id)
            || s.schematic
                .labels
                .iter()
                .any(|l| l.id == id && (l.global || l.power.is_some()))
        {
            self.status = "Select one wire, ordinary label or junction first".into();
        } else if !self.targets_allowed(ids.iter().copied()) {
            self.status =
                "Physical Connection blocked · selection filter excludes part of the run".into();
        } else {
            self.release_trace(false);
            self.selection.replace(None);
            self.selection.ids = ids;
            self.status = format!("{} physically connected objects", self.selection.ids.len());
        }
    }

    pub(super) fn connection_at(&mut self, state: &ProjectState, view: &View, pos: Pos2) {
        if let Some(rev) = self.revision {
            self.object_list.update(state, rev, self.tab);
        }
        self.sch_nets
            .update(state, self.documents.full_schematic.as_ref(), self.revision);
        let mut items = self.context_candidates(state, view, pos);
        items.retain(|(id, _)| {
            self.sch_nets
                .drawings
                .contains_key(&self.compiled_drawing(*id))
        });
        match items.as_slice() {
            [(id, _)] => self.select_connection(*id),
            [] => self.status = "Click a selectable connection object · Esc cancels".into(),
            _ => self.pcb_ui.picker = Some((pos, items)),
        }
    }

    pub(super) fn select_connection(&mut self, id: Id) {
        if !self.targets_allowed(std::iter::once(id)) {
            self.status = "Connection blocked by selection filter".into();
            return;
        }
        let Some(state) = self.state.clone() else {
            return;
        };
        self.selection.replace(None);
        self.navigate_wire(&state, id);
        if !self.selection.ids.contains(&id) {
            self.status = "No connection here · click another object or Esc to cancel".into();
            return;
        }
        self.apply_results(
            self.selection.ids.clone(),
            query_panel::Options {
                display: query_panel::Display::Dim,
                ..Default::default()
            },
            None,
            None,
        );
        self.status = format!(
            "Selected {} schematic connection objects · {} to remove dimming",
            self.selection.ids.len(),
            self.command_tip(EditorAction::ClearFilter)
        );
        self.tool = Tool::Select;
    }

    pub(super) fn navigate_wire(&mut self, state: &ProjectState, id: Id) {
        self.release_trace(false);
        self.sch_nets
            .update(state, self.documents.full_schematic.as_ref(), self.revision);
        let physical = self.compiled_drawing(id);
        if let Some(mut group) = {
            let mut project = state.clone();
            if let Some(s) = &self.documents.full_schematic {
                project.schematic.clone_from(s);
            }
            eda_engine::bus::groups(&project)
                .into_iter()
                .find(|g| g.drawings.contains(&physical))
        } {
            let mut names = Vec::new();
            for n in &self.sch_nets.nets {
                if n.drawing_ids.iter().any(|id| group.members.contains(id)) {
                    names.extend(n.names.iter().cloned());
                    group.drawings.extend(n.drawing_ids.iter().copied());
                }
            }
            self.sch_nets.trace = group.drawings;
            self.show_trace();
            self.status = format!("Bus · {} · Esc clears", names.join(", "));
            return;
        }
        if let Some(net) = self
            .sch_nets
            .nets
            .iter()
            .find(|n| n.drawing_ids.contains(&physical))
        {
            self.sch_nets.selected = Some(physical);
            self.sch_nets.channel = self.documents.hierarchy.compiled;
            self.sch_nets.page = state.schematic.sheets.first().map(|p| p.id);
            self.selection.replace(None);
            self.selection.ids = self.net_selection(net);
            if let Some(active) = &self.state {
                selection::retain_present(&mut self.selection.ids, active, self.tab);
            }
            self.refresh_selection();
            self.reveal(PanelTab::Navigator);
        }
    }
    pub(super) fn schematic_nets_panel(&mut self, ui: &mut egui::Ui) {
        let Some(state) = &self.state else {
            return;
        };
        self.sch_nets
            .update(state, self.documents.full_schematic.as_ref(), self.revision);
        let full = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&state.schematic);
        let mut open = None;
        ui.strong("Compiled Documents");
        ui.add_enabled(
            self.tool == Tool::Select
                && !self.documents.hierarchy.gesture()
                && !self.documents.hierarchy.navigate
                && !self.block_editor.busy()
                && !self.dragging,
            egui::Checkbox::new(&mut self.sch_nets.interactive, "Interactive Navigation"),
        );
        ui.horizontal_wrapped(|ui| {
            for (i, name) in ["Full Tree", "Flattened", "Individual"].iter().enumerate() {
                if ui
                    .selectable_value(&mut self.sch_nets.scope, i as u8, *name)
                    .clicked()
                {
                    self.sch_nets.channel = None;
                    self.sch_nets.selected = None;
                    self.sch_nets.page = None;
                }
            }
        });
        for row in document_rows(full, self.sch_nets.scope == 0) {
            let tab = row.page.file.map_or(Tab::Schematic, |f| Tab::Child(f.0));
            let selected =
                self.sch_nets.page == Some(row.page.id) && self.sch_nets.channel == row.channel;
            let pad = "   ".repeat(row.depth);
            let response = if let Some((_, name)) = row.channel.zip(row.name) {
                ui.selectable_label(selected, format!("{pad}{name} · compiled"))
                    .on_hover_text(format!(
                        "{} · switch to Editor to edit the shared source",
                        row.page.name
                    ))
            } else {
                ui.selectable_label(selected, format!("{pad}{}", row.page.name))
                    .on_hover_text("Click to filter compiled objects · double-click for source")
            };
            if response.clicked() {
                self.sch_nets.page = Some(row.page.id);
                self.sch_nets.channel = row.channel;
                self.sch_nets.selected = None;
                if row.channel.is_some() || response.double_clicked() {
                    open = Some((tab, row.channel));
                }
            }
        }
        if let Some((tab, compiled)) = open {
            self.select_tab(tab);
            if self.tab != tab {
                return;
            }
            self.selection.replace(None);
            self.documents.hierarchy.compiled = compiled;
            self.show_trace();
            return;
        }
        if self.sch_nets.scope == 2 && self.sch_nets.page.is_none() {
            self.sch_nets.page = state.schematic.sheets.first().map(|p| p.id);
            self.sch_nets.channel = self.documents.hierarchy.compiled;
        }
        if self.sch_nets.scope != 2 && ui.link("All documents").clicked() {
            self.sch_nets.channel = None;
            self.sch_nets.selected = None;
            self.sch_nets.page = None;
        }
        ui.strong("Nets");
        for net in &self.sch_nets.nets {
            if let Some(page) = self.sch_nets.page
                && !net.pins.iter().any(|pin| {
                    self.sch_nets
                        .parts
                        .get(&pin.component_id)
                        .is_some_and(|(id, tab, _)| {
                            self.sch_nets.channel.is_none_or(|t| *tab == Some(t))
                                && full
                                    .components
                                    .iter()
                                    .any(|part| part.id == *id && part.sheet_id == page)
                        })
                })
                && !net.drawing_ids.iter().any(|id| {
                    self.sch_nets
                        .drawings
                        .get(id)
                        .is_some_and(|(_, sheet, tab)| {
                            *sheet == page && self.sch_nets.channel.is_none_or(|t| *tab == Some(t))
                        })
                })
            {
                continue;
            }
            let Some(&id) = net.drawing_ids.first() else {
                continue;
            };
            let name = net
                .names
                .first()
                .cloned()
                .unwrap_or_else(|| format!("Unnamed · {} pins", net.pins.len()));
            let selected = self
                .sch_nets
                .selected
                .is_some_and(|old| net.drawing_ids.contains(&old));
            if ui.selectable_label(selected, name).clicked() {
                self.sch_nets.selected = Some(id);
                self.selection.replace(None);
                self.selection.ids = self.net_selection(net);
                if let Some(active) = &self.state {
                    selection::retain_present(&mut self.selection.ids, active, self.tab);
                }
            }
        }
        if let Some(net) = self.sch_nets.nets.iter().find(|n| {
            self.sch_nets
                .selected
                .is_some_and(|id| n.drawing_ids.contains(&id))
        }) {
            ui.strong(format!("Pins on net ({})", net.pins.len()));
            let mut rows: Vec<_> = net
                .pins
                .iter()
                .filter_map(|pin| {
                    self.sch_nets
                        .parts
                        .get(&pin.component_id)
                        .map(|(part, instance, name)| {
                            (
                                format!("{}-{}", name, pin.number),
                                *part,
                                *instance,
                                pin.position,
                            )
                        })
                })
                .collect();
            rows.sort_by(|a, b| a.0.cmp(&b.0));
            let mut jump = None;
            for (name, id, instance, at) in rows {
                if ui.link(name).clicked() {
                    jump = Some((id, instance, at));
                }
            }
            if let Some((id, instance, at)) = jump {
                let tab = self.tab_for_object(id);
                self.select_tab(tab);
                if self.tab != tab {
                    return;
                }
                self.documents.hierarchy.compiled = instance;
                self.selection.replace(Some(id));
                self.focused = Some((tab, at));
                self.jump_marker = self.focused;
            }
        }
    }
}

impl DesktopApp {
    pub(super) fn net_tooltip(&mut self, ui: &mut egui::Ui, state: &ProjectState, id: Id) {
        self.sch_nets
            .update(state, self.documents.full_schematic.as_ref(), self.revision);
        let physical = self.compiled_drawing(id);
        if let Some(net) = self
            .sch_nets
            .nets
            .iter()
            .find(|n| n.drawing_ids.contains(&physical))
        {
            ui.strong(if net.names.is_empty() {
                "Unnamed".into()
            } else {
                net.names.join(" / ")
            });
            ui.label(format!(
                "Logical net · {} pins · {} objects",
                net.pins.len(),
                net.drawing_ids.len()
            ));
            ui.label(format!(
                "Physical connection · {} objects",
                eda_engine::connectivity::connected_drawing(state, id).len()
            ));
            ui.weak("Alt+click to highlight in Navigator");
        }
    }
}

#[test]
fn navigator_preserves_channel_across_net_selection_and_board_return() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    let state = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_hierarchical/power_io.edaproj"),
    )
    .unwrap();
    let root = state
        .schematic
        .sheets
        .iter()
        .find(|s| s.file.is_none())
        .unwrap();
    let child = root.symbols[0].child;
    let original = root.symbols[0].id;
    let parent = root.id;
    let mut e = eda_engine::Engine::new(state);
    let second = e
        .execute(
            e.revision(),
            Command::PlaceSheetInstance {
                parent,
                child,
                name: "IO2".into(),
                position: eda_engine::Coordinate {
                    x: "60".into(),
                    y: "150".into(),
                    unit: eda_model::Unit::Millimeter,
                },
            },
        )
        .unwrap()
        .changed_object_ids[0];
    let proposal = eda_engine::eco::propose(e.snapshot(), e.revision());
    assert_eq!(proposal.rows.len(), 6);
    e.execute(
        e.revision(),
        Command::ApplyEco {
            enabled_row_ids: proposal.rows.iter().map(|r| r.id).collect(),
            proposal,
        },
    )
    .unwrap();
    let state = e.snapshot();
    eda_format::project_io::save_all(&path, state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    app.preferences = Default::default();
    let label = state
        .schematic
        .labels
        .iter()
        .find(|l| l.sheet_id == child && l.name == "IO_IN")
        .unwrap();
    let part = state
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "U2")
        .unwrap();
    for (tab, name, package) in [
        (
            second,
            "IO_IN_IO2",
            channels::scoped(second, part.physical_id()),
        ),
        (original, "IO_IN", part.physical_id()),
    ] {
        app.select_tab(app.tab_for_object(part.id));
        app.documents.hierarchy.compiled = Some(tab);
        app.navigate_wire(state, label.id);
        assert!(app.selection.ids.contains(&label.id));
        let net = app
            .sch_nets
            .nets
            .iter()
            .find(|n| n.drawing_ids.contains(&app.sch_nets.selected.unwrap()))
            .unwrap();
        assert_eq!(net.names, [name]);
        assert!(net.pins.iter().any(|p| {
            app.sch_nets
                .parts
                .get(&p.component_id)
                .is_some_and(|(id, channel, _)| *id == part.id && *channel == Some(tab))
        }));
        let pcb = state
            .pcb
            .components
            .iter()
            .find(|p| p.source_component_id == package)
            .unwrap();
        let pad = state
            .pcb
            .pads
            .iter()
            .find(|p| p.component_id == pcb.id && p.number == "2")
            .unwrap();
        let (_, _, at) =
            eda_engine::eco::reference_target(state, package, Some(pad.footprint_pad_id)).unwrap();
        let view = View {
            pcb_origin: None,
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::splat(800.)),
            camera: Camera {
                scale: 25.,
                vertical: 1.,
                center: Vec2::ZERO,
            },
        };
        app.probe_at(state, &view, view.screen(at), true);
        assert_eq!(app.tab, Tab::Pcb, "{}", app.status);
        assert_eq!(app.selection.single(), Some(pad.id));
        assert!(app.documents.hierarchy.compiled.is_none());
        assert!(app.status.contains(&format!("{}-2", pcb.designator)));
        app.select_tab(app.tab_for_object(part.id));
        app.documents.hierarchy.compiled = Some(tab);
        app.selection.replace(Some(part.id));
        app.jump_to_counterparts();
        assert_eq!(app.tab, Tab::Pcb);
        assert_eq!(app.selection.single(), Some(pcb.id));
        app.jump_to_counterparts();
        assert_eq!(app.selection.single(), Some(part.id));
        assert_eq!(app.documents.hierarchy.compiled, Some(tab));
    }
}

#[test]
fn physical_connection_is_atomic_and_named_connection_dims_remote_peers_together() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    let state = eda_engine::fixture::power_io();
    eda_format::project_io::save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    let aliases: Vec<_> = state
        .schematic
        .labels
        .iter()
        .filter(|l| l.name == "IO_IN")
        .map(|l| l.id)
        .collect();
    let seed = aliases[0];
    app.selection.replace(Some(seed));
    app.sch_filter.wires = false;
    app.physical_connection();
    assert_eq!(app.selection.single(), Some(seed));
    assert!(app.status.contains("filter"));
    app.sch_filter.wires = true;
    app.selection.narrowed = Some((aliases.clone(), vec![seed]));
    app.physical_connection();
    assert_eq!(app.selection.single(), Some(seed));
    app.selection.narrowed = None;
    app.physical_connection();
    assert_eq!(app.selection.ids.len(), 2);
    assert!(!app.selection.ids.contains(&aliases[1]));
    app.bar_tool(Tool::SelectConnection);
    app.select_connection(seed);
    assert_eq!(app.selection.ids.len(), 4);
    assert!(app.selection.ids.contains(&aliases[1]));
    let filter = &app.documents.filters[&app.tab];
    assert!(filter.display == query_panel::Display::Dim);
    assert_eq!(filter.ids, app.selection.ids);
    app.clear_filter();
    assert_eq!(app.selection.ids.len(), 4);
    let rail = state
        .schematic
        .labels
        .iter()
        .find(|l| l.name == "+5V")
        .unwrap();
    app.selection.replace(Some(rail.id));
    app.physical_connection();
    assert_eq!(app.selection.ids.len(), 10);
    let junction = state
        .schematic
        .junctions
        .iter()
        .find(|j| app.selection.ids.contains(&j.id))
        .unwrap();
    app.selection.replace(Some(junction.id));
    app.physical_connection();
    assert_eq!(app.selection.ids.len(), 10);
}

#[test]
fn nested_tree_retains_original_and_scoped_parent_chains() {
    let full = hierarchy::controller::build().schematic;
    let rows = document_rows(&full, true);
    let banks = rows
        .iter()
        .filter(|r| r.page.name == "Bank")
        .collect::<Vec<_>>();
    assert_eq!(banks.len(), 2);
    let mut leaves = rows.iter().filter(|r| r.page.name == "IO");
    for bank in banks {
        assert_eq!(bank.depth, 1);
        for symbol in &bank.page.symbols {
            let leaf = leaves.next().unwrap();
            let scope = channels::drawing_scope(&full, bank.channel);
            let expected = scope.map_or(symbol.id, |i| channels::scoped(i, symbol.id));
            assert_eq!(leaf.depth, 2);
            assert_eq!(leaf.channel, Some(expected));
            assert!(leaf.name.is_some());
        }
    }
    assert!(leaves.next().is_none());
    assert_eq!(
        rows.iter()
            .filter(|r| r.name.as_deref() == Some("BankB_Zone4"))
            .count(),
        1
    );
    assert!(
        document_rows(&full, false)
            .iter()
            .any(|r| r.page.name == "IO" && r.channel.is_none())
    );
}

#[test]
fn hierarchy_switch_clears_pin_detail_but_preserves_broad_browsing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("controller.edaproj");
    let state = hierarchy::controller::build();
    eda_format::project_io::save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    let leaf = state
        .schematic
        .sheets
        .iter()
        .find(|s| s.name == "IO")
        .unwrap();
    let root = state.schematic.sheets[0].id;
    let tab = channels::views(&state.schematic, leaf.id)[7].0;
    app.select_tab(Tab::Child(leaf.file.unwrap().0));
    for (scope, filter) in [(0, None), (1, Some(root)), (0, Some(root)), (2, Some(root))] {
        app.sch_nets.scope = scope;
        app.sch_nets.page = filter;
        app.sch_nets.channel = None;
        app.sch_nets.selected = Some(root);
        app.set_hierarchy_channel(Some(tab));
        assert_eq!(app.documents.hierarchy.compiled, Some(tab));
        if filter.is_none() || scope == 1 {
            assert_eq!(app.sch_nets.page, filter);
            assert_eq!(app.sch_nets.channel, None);
            assert_eq!(app.sch_nets.selected, Some(root));
        } else {
            assert_eq!(app.sch_nets.page, Some(leaf.id));
            assert_eq!(app.sch_nets.channel, Some(tab));
            assert_eq!(app.sch_nets.selected, None);
        }
    }
}
