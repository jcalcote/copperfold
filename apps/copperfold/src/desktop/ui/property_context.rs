//! Search the visible selection's properties independently of the selection filter.
use super::*;
use eda_model::BoardComponent;

#[derive(Default)]
pub(super) struct Context {
    owner: Option<(Tab, Vec<Id>)>,
    query: String,
    parameters: bool,
}

impl Context {
    fn search(&mut self, ui: &mut egui::Ui, tab: Tab, ids: &[Id]) {
        if self
            .owner
            .as_ref()
            .is_none_or(|(t, old)| *t != tab || old != ids)
        {
            self.owner = Some((tab, ids.to_vec()));
            self.query.clear();
            self.parameters = false;
        }
        let field = panel_tools::search_field(ui, &mut self.query);
        if field.lost_focus() {
            net_labels::finish_numeric(ui);
        }
    }

    pub(super) fn matches(&self, keywords: &str) -> bool {
        keywords
            .to_lowercase()
            .contains(&self.query.trim().to_lowercase())
    }
}

fn parameter_rows(s: &ProjectState, c: &BoardComponent) -> Vec<(String, String)> {
    let mut rows = vec![("Designator".into(), c.designator.clone())];
    if let Some(f) = s
        .footprints
        .footprints
        .iter()
        .find(|f| f.id == c.footprint_id)
    {
        rows.push(("Footprint".into(), f.name.clone()));
    }
    for part in s
        .schematic
        .components
        .iter()
        .filter(|p| p.physical_id() == c.source_component_id)
    {
        rows.push(("Value".into(), part.value.clone()));
        if let Some(sym) = s
            .symbols
            .symbols
            .iter()
            .find(|sym| sym.id == part.symbol_id)
        {
            for field in eda_engine::parameters::fields(sym, &part.part_options) {
                let value = eda_engine::parameters::raw(
                    field,
                    &part.part_options,
                    &part.designator,
                    &part.value,
                );
                rows.push((field.name.clone(), value.into()));
            }
        }
    }
    rows
}

impl DesktopApp {
    pub(super) fn properties(&mut self, ui: &mut egui::Ui) {
        self.refresh_selection();
        self.post_selection(ui);
        if self.tab == Tab::Pcb
            && self.tool == Tool::Select
            && self.selection.ids.is_empty()
            && !self.dragging
            && !self.primitive.placing
            && self.health_properties(ui)
        {
            return;
        }
        let selection = &self.selection;
        let contextual = self.tool == Tool::Select
            && !selection.ids.is_empty()
            && selection.captions.is_empty()
            && selection.pins.is_empty()
            && self.state.as_ref().is_some_and(|s| {
                if self.tab == Tab::Pcb {
                    !self.primitive.placing
                        && !self.dragging
                        && s.pcb.components.iter().any(|c| selection.contains(c.id))
                } else {
                    self.tab.is_schematic()
                        && self.documents.hierarchy.compiled.is_none()
                        && s.schematic
                            .labels
                            .iter()
                            .any(|l| l.power.is_none() && selection.contains(l.id))
                }
            });
        if !contextual {
            self.property_context = Context::default();
            self.properties_body(ui);
            return;
        }
        // Keep the count in view while details scroll. Give the inner editor
        // its own scroll origin when changing owners.
        let count = selection.selected_count();
        let rect = ui.available_rect_before_wrap();
        let id = ui.scope_id().with(("details", self.tab, &selection.ids));
        egui::ScrollArea::vertical()
            .id_salt(id)
            .max_height((rect.height() - 26.).max(60.))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width((rect.width() - 12.).max(60.));
                self.properties_body(ui);
            });
        ui.separator();
        ui.small(count);
    }

    pub(super) fn property_search(&mut self, ui: &mut egui::Ui) {
        self.property_context
            .search(ui, self.tab, &self.selection.ids);
    }

    pub(super) fn component_details(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        parts: &[&BoardComponent],
    ) -> bool {
        ui.horizontal_wrapped(|ui| {
            ui.strong("Component");
            if let [c] = parts {
                ui.label(&c.designator);
            }
        });
        self.property_search(ui);
        let mut rows = vec![];
        for c in parts {
            for (key, value) in parameter_rows(s, c) {
                if self.property_context.matches(&format!("{key} {value}")) {
                    rows.push((&c.designator, key, value));
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            ui.selectable_value(
                &mut self.property_context.parameters,
                false,
                format!("General ({})", parts.len()),
            );
            ui.selectable_value(
                &mut self.property_context.parameters,
                true,
                format!("Parameters ({})", rows.len()),
            );
        });
        ui.separator();
        if self.property_context.parameters {
            if rows.is_empty() {
                ui.weak("No matching parameters");
            }
            for (owner, key, value) in rows {
                ui.horizontal_wrapped(|ui| {
                    if parts.len() > 1 {
                        ui.weak(owner);
                    }
                    ui.strong(key);
                    ui.label(egui::RichText::new(value).color(ui.visuals().hyperlink_color));
                });
            }
            return true;
        }
        let matches = |text: &str| self.property_context.matches(text);
        let location = matches("Location X Y mm locked rotation angle layer side top bottom");
        let pads = matches(
            "Pads connections stacks model footprint assembly participation holes process windows",
        );
        let swap = matches("General swapping options swap pins parts configure");
        let overlay = matches("Overlay designator stroke width text strings dimension");
        let drag = matches("Comp Drag Connected Tracks move");
        let [c] = parts else {
            if location {
                ui.strong("Location");
                let origin = self.pcb_ui.origin;
                for (key, values) in [
                    (
                        "X (mm)",
                        parts
                            .iter()
                            .map(|c| selection::width_mm(c.position.x - origin.x))
                            .collect::<Vec<_>>(),
                    ),
                    (
                        "Y (mm)",
                        parts
                            .iter()
                            .map(|c| selection::width_mm(c.position.y - origin.y))
                            .collect(),
                    ),
                    (
                        "Rotation",
                        parts
                            .iter()
                            .map(|c| format!("{}°", c.rotation.signed()))
                            .collect(),
                    ),
                    (
                        "Layer",
                        parts
                            .iter()
                            .map(|c| {
                                if c.bottom {
                                    "Bottom".into()
                                } else {
                                    "Top".into()
                                }
                            })
                            .collect(),
                    ),
                    (
                        "Locked",
                        parts
                            .iter()
                            .map(|c| board_move::locked(s, c.id).to_string())
                            .collect(),
                    ),
                ] {
                    let value = if values.iter().all(|v| v == &values[0]) {
                        values[0].as_str()
                    } else {
                        "Multiple values"
                    };
                    ui.label(format!("{key}  {value}"));
                }
                ui.weak("Select one component to edit its location.");
            }
            if !location && !overlay {
                ui.weak("No matching group properties");
            }
            return !overlay;
        };
        if location {
            self.pcb_general(ui, s, c);
        }
        if pads {
            let source = s
                .schematic
                .components
                .iter()
                .find(|p| p.physical_id() == c.source_component_id);
            pad_stack::participation(ui, c, source.map(|p| &p.part_options));
            if c.hardware.is_none() {
                self.pad_connections(ui, s, c.id, None);
            }
            if let Some(fp) = s
                .footprints
                .footprints
                .iter()
                .find(|f| f.id == c.footprint_id)
            {
                ui.label(format!("Footprint  {}", fp.name));
                if !fp.holes.is_empty() || !fp.process_windows.is_empty() {
                    pad_stack::nonconductive(ui, c, fp);
                    if ui.button("Pad Stacks…").clicked() {
                        self.open_layout(layout_tools::Mode::Lands, None);
                    }
                }
            }
        }
        if swap {
            self.board_units(ui, s, c);
        }
        if overlay {
            if ui.button("Overlay Designator…").clicked() {
                self.designator_editor = Some((*c).into());
            }
            self.text_children(ui, s, Some(c.id));
        }
        if !location && !pads && !swap && !overlay && !drag {
            ui.weak("No matching properties");
        }
        !drag
    }
}

#[test]
fn property_search_preserves_selection_and_is_scoped_to_the_current_owner() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("parts.edaproj");
    let state = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    eda_format::project_io::save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    app.tab = Tab::Pcb;
    let c = &state.pcb.components[0];
    let other = state.pcb.components[1].id;
    let track = state.pcb.tracks[0].id;
    let ctx = egui::Context::default();
    let render = |app: &mut DesktopApp| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(224., 380.))),
                ..Default::default()
            },
            |ui| app.properties(ui),
        );
        output.textures_delta.clear();
        output
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    app.selection
        .filter_types(vec![c.id, track], vec![c.id], false);
    let text = render(&mut app);
    assert!(text.iter().any(|s| s == "General (1)"), "{text:?}");
    assert!(text.iter().any(|s| s == "X (mm)"));
    app.property_context.query = "Footprint".into();
    app.property_context.parameters = true;
    let text = render(&mut app);
    assert!(text.iter().any(|s| s == "Parameters (1)"), "{text:?}");
    assert!(!text.iter().any(|s| s == "X (mm)"));
    assert_eq!(app.selection.single(), Some(c.id));
    assert_eq!(
        app.selection.narrowed.as_ref().unwrap().original,
        vec![c.id, track]
    );
    app.selection.pick(Some(other), true);
    let text = render(&mut app);
    assert!(text.iter().any(|s| s == "General (2)"), "{text:?}");
    assert!(text.iter().any(|s| s.contains("Multiple values")));
    assert!(app.selection.narrowed.is_none());
    assert!(app.property_context.query.is_empty());
    assert_eq!(app.revision.unwrap().sequence, 0);
}
