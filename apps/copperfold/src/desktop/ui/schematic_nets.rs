use super::*;
use eda_engine::connectivity::{CompiledNet, compile};

#[derive(Default)]
pub(super) struct NetNavigator {
    revision: Option<ProjectRevision>,
    nets: Vec<CompiledNet>,
    selected: Option<Id>,
    scope: u8,
    pub(super) page: Option<Id>,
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
    pub(super) fn navigate_wire(&mut self, state: &ProjectState, id: Id) {
        self.sch_nets
            .update(state, self.documents.full_schematic.as_ref(), self.revision);
        if let Some(net) = self
            .sch_nets
            .nets
            .iter()
            .find(|n| n.drawing_ids.contains(&id))
        {
            self.sch_nets.selected = Some(id);
            self.selection.replace(None);
            self.selection.ids = net.drawing_ids.clone();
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
                    self.sch_nets.page = None;
                }
            }
        });
        let mut pages = Vec::new();
        let mut stack: Vec<_> = full
            .sheets
            .iter()
            .filter(|p| full.instances(p.id).next().is_none())
            .map(|p| (p, 0usize))
            .collect();
        while let Some((page, depth)) = stack.pop() {
            pages.push((page, depth));
            for child in page
                .symbols
                .iter()
                .filter(|sym| sym.channel.is_none())
                .rev()
            {
                if let Some(peer) = full.sheets.iter().find(|p| p.id == child.child) {
                    stack.push((peer, depth + 1));
                }
            }
        }
        for (page, depth) in pages {
            let tab = page.file.map_or(Tab::Schematic, |f| Tab::Child(f.0));
            let pad = if self.sch_nets.scope == 0 {
                "   ".repeat(depth)
            } else {
                String::new()
            };
            let row = ui
                .selectable_label(
                    self.sch_nets.page == Some(page.id),
                    format!("{pad}{}", page.name),
                )
                .on_hover_text("Click to filter compiled objects · double-click for source");
            if row.clicked() {
                self.sch_nets.page = Some(page.id);
                self.sch_nets.selected = None;
            }
            if row.double_clicked() {
                open = Some((tab, None));
            }
            if self.sch_nets.scope == 0 && full.repeated(page.id) {
                for (id, name) in eda_engine::channels::views(full, page.id) {
                    if ui.link(format!("{pad}   {name} · compiled")).clicked() {
                        open = Some((tab, Some(id)));
                    }
                }
            }
        }
        if let Some((tab, compiled)) = open {
            self.select_tab(tab);
            self.documents.hierarchy.compiled = compiled;
            return;
        }
        if self.sch_nets.scope == 2 && self.sch_nets.page.is_none() {
            self.sch_nets.page = state.schematic.sheets.first().map(|p| p.id);
        }
        if self.sch_nets.scope != 2 && ui.link("All documents").clicked() {
            self.sch_nets.page = None;
        }
        ui.strong("Nets");
        for net in &self.sch_nets.nets {
            if let Some(page) = self.sch_nets.page
                && !net.pins.iter().any(|pin| {
                    eda_engine::channels::locate(full, pin.component_id)
                        .is_some_and(|(c, _, _)| c.sheet_id == page)
                })
                && !net.drawing_ids.iter().any(|id| {
                    full.sheets.iter().any(|p| {
                        p.id == page
                            && self.tab_for_object(*id)
                                == p.file.map_or(Tab::Schematic, |f| Tab::Child(f.0))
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
                self.selection.ids = net.drawing_ids.clone();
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
                    eda_engine::channels::locate(
                        self.documents
                            .full_schematic
                            .as_ref()
                            .unwrap_or(&state.schematic),
                        pin.component_id,
                    )
                    .map(|(part, instance, name)| {
                        (
                            format!("{}-{}", name, pin.number),
                            part.id,
                            instance,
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
        if let Some(net) = self
            .sch_nets
            .nets
            .iter()
            .find(|n| n.drawing_ids.contains(&id))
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
