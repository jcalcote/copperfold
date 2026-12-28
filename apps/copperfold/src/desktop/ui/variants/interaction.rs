use super::*;

impl DesktopApp {
    pub(super) fn selected_occurrences(&self) -> HashSet<Id> {
        let Some(s) = self.state.as_ref() else {
            return HashSet::new();
        };
        if self.tab == Tab::Pcb {
            return s
                .pcb
                .components
                .iter()
                .filter(|p| self.selection.contains(p.id))
                .map(|p| p.source_component_id)
                .collect();
        }
        if !self.tab.is_schematic() {
            return HashSet::new();
        }
        let sch = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&s.schematic);
        eda_engine::channels::physical_occurrences(sch)
            .filter(|(c, _, tab, _)| {
                self.selection.contains(c.id) && *tab == self.documents.hierarchy.compiled
            })
            .map(|(_, id, _, _)| id)
            .collect()
    }
    pub(super) fn show_variations(&mut self, ids: HashSet<Id>) {
        let m = &mut self.variants;
        m.open_all();
        m.differences = false;
        m.editor_scope = Some(ids.clone());
        m.selected = ids;
        m.collapsed.clear();
        m.expanded = true;
        self.show_owner();
    }
    fn toggle_occurrences(&mut self, ids: HashSet<Id>) {
        let Some(variant_id) = self.variants.active else {
            return;
        };
        let command = Command::VaryComponents {
            variant_id,
            component_ids: ids.iter().copied().collect(),
            change: VariationEdit::Toggle,
        };
        if ids.len() == 1 {
            let placing = self.variants.placing;
            if self.execute_result(command) && placing {
                self.variants.placing = true;
            }
            return;
        }
        self.show_variations(ids.clone());
        if let Some(mut s) = self.state.clone() {
            if let Some(sch) = &self.documents.full_schematic {
                s.schematic = sch.clone()
            }
            let labels = population::rows(&s)
                .into_iter()
                .filter(|r| ids.contains(&r.id))
                .map(|r| r.binding.label)
                .collect::<Vec<_>>();
            self.variants.pending = Some((
                command,
                format!(
                    "Toggle Fitted/Not Fitted · {} · {}",
                    name(&s, Some(variant_id)),
                    labels.join(", ")
                ),
            ));
        }
    }

    pub(in crate::desktop::ui) fn variant_bar(&mut self, ui: &mut egui::Ui) {
        if self.variants.active.is_none()
            || !self.tab.is_schematic()
            || self.documents.hierarchy.compiled.is_none()
        {
            self.variants.placing = false;
            return;
        }
        let selected = self.selected_occurrences();
        ui.horizontal_wrapped(|ui| {
            ui.weak("Variant Active Bar");
            if ui
                .selectable_label(self.variants.placing, "Toggle Fitted/Not Fitted")
                .clicked()
            {
                if selected.is_empty() {
                    self.variants.placing = !self.variants.placing
                } else {
                    self.toggle_occurrences(selected.clone())
                }
            }
            if ui
                .add_enabled(
                    selected.len() == 1,
                    egui::Button::new("Choose Alternate Part…"),
                )
                .clicked()
            {
                self.show_variations(selected.clone());
                self.variants.choosing = selected.iter().next().copied();
            }
            if ui.button("Variants…").clicked() {
                if selected.is_empty() {
                    self.variants.open_all()
                } else {
                    self.show_variations(selected.clone())
                }
            }
        });
        if self.variants.placing {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.variants.placing = false;
            }
            ui.label("Click a component to toggle · Esc or right-click ends");
        }
    }

    pub(in crate::desktop::ui) fn variation_pointer(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        state: &ProjectState,
        view: &View,
    ) -> bool {
        if !self.variants.placing || !response.hovered() {
            return false;
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        if response.secondary_clicked() {
            self.variants.placing = false;
            return true;
        }
        if response.clicked() {
            if let Some(id) = response
                .interact_pointer_pos()
                .and_then(|p| schematic_component_at(state, view, p, 8.))
                && let Some(c) = state.schematic.components.iter().find(|c| c.id == id)
            {
                self.toggle_occurrences([c.physical_id()].into());
            }
            return true;
        }
        false
    }
    pub(in crate::desktop::ui) fn variation_context(
        &mut self,
        ui: &mut egui::Ui,
        state: &ProjectState,
        view: &View,
    ) {
        let Some(id) = self
            .selection
            .wire_context
            .and_then(|pos| schematic_component_at(state, view, pos, 8.))
        else {
            return;
        };
        let Some(part) = state.schematic.components.iter().find(|c| c.id == id) else {
            return;
        };
        let target = part.physical_id();
        ui.add_enabled_ui(self.variants.active.is_some(), |ui| {
            ui.menu_button("Part Actions", |ui| {
                ui.strong(&part.designator);
                if ui.button("Toggle Fitted/Not Fitted").clicked() {
                    self.toggle_occurrences([target].into());
                    ui.close()
                }
                if ui.button("Choose Alternate Part…").clicked() {
                    self.show_variations([target].into());
                    self.variants.choosing = Some(target);
                    ui.close()
                }
                if ui.button("Variants…").clicked() {
                    let mut selected = self.selected_occurrences();
                    if selected.is_empty() {
                        selected.insert(target);
                    }
                    self.show_variations(selected);
                    ui.close()
                }
            });
        });
    }
}

#[test]
fn variant_occurrences_compiled_toggle_revision_and_group_confirmation() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("Dual.cfproj");
    let (state, _) = eda_engine::kicad_project::convert_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/variant_channels/Dual.kicad_pro"),
    )?;
    eda_format::project_io::save_all(&file, &state)?;
    let host = Host::start(&file, SessionMode::Visible)?;
    let mut app = DesktopApp::new(Client::attach(&file)?, Some(host));
    let rows = population::rows(&state);
    let diode = rows.iter().find(|r| r.designator == "D2").unwrap();
    let resistor = rows.iter().find(|r| r.designator == "R2").unwrap();
    app.select_tab(app.tab_for_object(diode.source_id));
    app.selection.replace(Some(diode.source_id));
    assert!(app.selected_occurrences().is_empty());
    app.set_hierarchy_channel(diode.tab);
    assert_eq!(app.selected_occurrences(), [diode.id].into());
    assert!(app.execute_result(Command::CreateVariant {
        name: "Test".into(),
        description: String::new(),
        copy_from: None
    }));
    let variant = *app
        .state
        .as_ref()
        .unwrap()
        .manifest
        .variants
        .keys()
        .next()
        .unwrap();
    app.variants.active = Some(variant);
    app.toggle_occurrences([diode.id].into());
    let omitted = |app: &DesktopApp| {
        app.state.as_ref().unwrap().manifest.variants[&variant]
            .parts
            .keys()
            .copied()
            .collect::<Vec<_>>()
    };
    assert_eq!(omitted(&app), [diode.id]);
    app.change_history(false);
    assert!(omitted(&app).is_empty());
    app.change_history(true);
    assert_eq!(omitted(&app), [diode.id]);
    app.toggle_occurrences([diode.id, resistor.id].into());
    assert_eq!(omitted(&app), [diode.id]);
    app.variants.clear_drafts();
    assert_eq!(omitted(&app), [diode.id]);
    app.toggle_occurrences([diode.id, resistor.id].into());
    let (cmd, _) = app.variants.pending.take().unwrap();
    assert!(app.execute_result(cmd));
    assert_eq!(omitted(&app), [resistor.id]);
    app.select_tab(Tab::Pcb);
    let placement = state
        .pcb
        .components
        .iter()
        .find(|p| p.source_component_id == resistor.id)
        .unwrap();
    app.selection.replace(Some(placement.id));
    assert_eq!(app.selected_occurrences(), [resistor.id].into());
    Ok(())
}
