use super::*;

// Both the parent menu and a port jump must resolve the same occurrence.
pub(super) fn parent_link(
    full: &eda_model::Schematic,
    child: Id,
    instance: Option<Id>,
) -> Option<(Tab, &SheetSymbol, Option<Id>)> {
    for parent in &full.sheets {
        for sym in parent.symbols.iter().filter(|sym| sym.child == child) {
            let parent_instance = instance.and_then(|i| {
                let parents = eda_engine::channels::views(full, parent.id);
                if parents.len() < 2 {
                    return None;
                }
                parents.into_iter().find_map(|(v, _)| {
                    let scope = eda_engine::channels::drawing_scope(full, Some(v));
                    (scope.map_or(sym.id, |id| eda_engine::channels::scoped(id, sym.id)) == i)
                        .then_some(v)
                })
            });
            if instance.is_none_or(|i| sym.id == i) || parent_instance.is_some() {
                return Some((
                    parent.file.map_or(Tab::Schematic, |f| Tab::Child(f.0)),
                    sym,
                    parent_instance,
                ));
            }
        }
    }
    None
}

impl DesktopApp {
    pub(in crate::desktop::ui) fn begin_hierarchy_navigation(&mut self) {
        self.reset_editor_interaction();
        self.tool = Tool::Select;
        self.documents.hierarchy.navigate = true;
        self.status =
            "Up/Down Hierarchy · click a sheet symbol, entry or port · Esc cancels".into();
    }
    pub(super) fn jump_interface(&mut self, id: Id) {
        let Some(sheet) = self
            .state
            .as_ref()
            .and_then(|s| s.schematic.sheets.first())
            .cloned()
        else {
            return;
        };
        let Some(full) = self.documents.full_schematic.as_ref() else {
            return;
        };
        let instance = self.documents.hierarchy.compiled;
        for sym in &sheet.symbols {
            if sym.id == id
                && let Some(child) = full.sheets.iter().find(|p| p.id == sym.child)
            {
                let tab = child.file.map_or(Tab::Schematic, |f| Tab::Child(f.0));
                let views = eda_engine::channels::views(full, child.id);
                let compiled = (views.len() > 1).then(|| {
                    instance
                        .map(|i| eda_engine::channels::scoped(i, sym.id))
                        .filter(|i| views.iter().any(|(v, _)| v == i))
                        .unwrap_or(id)
                });
                self.select_tab(tab);
                if self.tab == tab {
                    self.set_hierarchy_channel(compiled);
                }
                return;
            }
            if let Some(t) = sym.entries.iter().find(|t| t.id == id) {
                self.follow_terminal(sym, t, true);
                return;
            }
        }
        // Automatic flat connectivity joins same-name ports, even on pages
        // that have sheet symbols without active entries.
        if let Some(t) = sheet.ports.iter().find(|t| t.id == id)
            && self
                .state
                .as_ref()
                .is_some_and(|s| s.manifest.automatic_root().is_some())
            && !full.sheets.iter().any(|p| {
                full.instances(p.id).next().is_none()
                    && p.symbols.iter().any(|s| !s.entries.is_empty())
            })
        {
            if let Some(other) = full
                .sheets
                .iter()
                .cycle()
                .take(full.sheets.len() * 2)
                .skip_while(|p| p.id != sheet.id)
                .skip(1)
                .take(full.sheets.len().saturating_sub(1))
                .flat_map(|p| &p.ports)
                .find(|p| p.name.to_lowercase() == t.name.to_lowercase())
            {
                let (tab, target, at) = (self.tab_for_object(other.id), other.id, other.position);
                self.select_tab(tab);
                if self.tab == tab {
                    self.set_hierarchy_channel(None);
                    self.selection.replace(Some(target));
                    self.focused = Some((tab, at));
                    self.jump_marker = self.focused;
                }
            } else {
                self.status = "No matching port on another sheet".into();
            }
            return;
        }
        if let Some(t) = sheet.ports.iter().find(|t| t.id == id)
            && let Some((_, sym, parent_instance)) = parent_link(full, sheet.id, instance)
        {
            let sym = sym.clone();
            if self.follow_terminal(&sym, t, false) {
                self.set_hierarchy_channel(parent_instance);
            }
            return;
        }
        self.status = "No linked sheet or matching terminal".into();
    }
    pub(super) fn symbol_actions(&mut self, ui: &mut egui::Ui, target: Option<Id>) {
        let Some(page) = self.state.as_ref().and_then(|s| s.schematic.sheets.first()) else {
            return;
        };
        let choices: Vec<_> = page
            .symbols
            .iter()
            .filter(|sym| target.is_none_or(|id| sym.id == id))
            .filter_map(|sym| {
                let child = self
                    .documents
                    .full_schematic
                    .as_ref()?
                    .sheets
                    .iter()
                    .find(|c| c.id == sym.child)?;
                Some((
                    sym.id,
                    child.file?.0,
                    sym.channel.as_ref().unwrap_or(&child.name).clone(),
                ))
            })
            .collect();
        if choices.is_empty() {
            return;
        }
        for label in [
            "Open Child Sheet",
            "Create Sheet From Sheet Symbol",
            "Rename Child Sheet…",
        ] {
            let mut chosen = None;
            if choices.len() == 1 {
                if ui.button(label).clicked() {
                    chosen = choices.first();
                }
            } else {
                ui.menu_button(label, |ui| {
                    for c in &choices {
                        if ui.button(&c.2).clicked() {
                            chosen = Some(c);
                        }
                    }
                });
            }
            if let Some(&(symbol, file, _)) = chosen {
                ui.close();
                match label {
                    "Open Child Sheet" => self.jump_interface(symbol),
                    "Create Sheet From Sheet Symbol" => {
                        let created = self.execute_result(action(Edit::Populate { symbol }));
                        if created || self.status.contains("already contains") {
                            self.select_tab(Tab::Child(file));
                        }
                    }
                    _ => self.rename_child(file),
                }
            }
        }
        if let Some(instance) = target {
            if ui.button("Open SubSheet").clicked() {
                self.jump_interface(instance);
                ui.close();
            }
            if ui.button("Synchronize Sheet Entries and Ports…").clicked() {
                self.documents.hierarchy.comparison = Some(Comparison {
                    instance: Some(instance),
                    focused: true,
                    ..Default::default()
                });
                ui.close();
            }
        }
    }
    pub(in crate::desktop::ui) fn hierarchy_context(
        &mut self,
        ui: &mut egui::Ui,
        state: &ProjectState,
        view: &View,
    ) {
        let Some(pos) = self.selection.wire_context else {
            return;
        };
        let Some(sheet) = state.schematic.sheets.first() else {
            return;
        };
        for sym in &sheet.symbols {
            let rect = symbol_rect(view, sym);
            if let Some(entry) = entry_hit(
                ui.painter(),
                view,
                sym,
                pos,
                self.preferences.wiring.entry_direction,
                state.manifest.exact_names(),
            ) {
                ui.menu_button("Sheet Entry Actions", |ui| {
                    if ui.button("Jump to Port").clicked() {
                        self.jump_interface(entry.id);
                        ui.close();
                    }
                    if !self.selection.contains(entry.id) {
                        self.selection.replace(Some(entry.id));
                    }
                    self.entry_actions(ui);
                });
                return;
            }
            if rect.contains(pos) {
                ui.menu_button("Sheet Symbol Actions", |ui| {
                    self.symbol_actions(ui, Some(sym.id))
                });
                return;
            }
        }
        if let Some(t) = sheet.ports.iter().find(|t| {
            port_rect(ui.painter(), view, state, t).contains(pos)
                || view.screen(t.position).distance(pos) < 6.
        }) {
            ui.menu_button("Port Actions", |ui| {
                if ui.button("Jump to Sheet Entry").clicked() {
                    self.jump_interface(t.id);
                    ui.close();
                }
            });
            return;
        }
        if !sheet.symbols.is_empty()
            && let Some(id) = wire_at(state, view, pos)
            && let Some(net) = eda_engine::connectivity::compile(state)
                .into_iter()
                .find(|n| n.drawing_ids.contains(&id))
            && let [name] = net.names.as_slice()
            && ui.button(format!("Place Sheet Entry · {name}")).clicked()
        {
            self.start_interface(1);
            self.documents.hierarchy.terminal = Some((true, name.clone()));
            ui.close();
        }
    }
    pub(in crate::desktop::ui) fn entry_actions(&mut self, ui: &mut egui::Ui) {
        let ids = self.selection.ids.clone();
        if ids.is_empty() {
            return;
        }
        let Some(owner) = self
            .state
            .as_ref()
            .and_then(|s| s.schematic.sheets.first())
            .and_then(|p| {
                p.symbols
                    .iter()
                    .find(|sym| ids.iter().all(|id| sym.entries.iter().any(|e| e.id == *id)))
            })
            .map(|s| s.id)
        else {
            return;
        };
        for (k, label) in [
            "Move Entries to Opposite Side    S",
            "Reverse Sheet Entries    V",
            "Toggle Entry I/O Type    T",
        ]
        .iter()
        .enumerate()
        {
            if ui.button(*label).clicked() {
                self.execute(action(Edit::Entries {
                    ids: ids.clone(),
                    owner,
                    offset: Point::default(),
                    opposite: k == 0,
                    reverse: k == 1,
                    toggle: k == 2,
                }));
                ui.close();
            }
        }
    }
}
pub(in crate::desktop::ui) fn entry_hit<'a>(
    p: &egui::Painter,
    view: &View,
    sym: &'a SheetSymbol,
    pos: Pos2,
    direction: bool,
    exact: bool,
) -> Option<&'a SheetTerminal> {
    sym.entries
        .iter()
        .find(|t| view.screen(t.position).distance(pos) <= 5.)
        .or_else(|| {
            entry_labels(p, view, sym, direction, exact, |_| Color32::BLACK)
                .into_iter()
                .find_map(|(t, _, bounds)| bounds.contains(pos).then_some(t))
        })
}
