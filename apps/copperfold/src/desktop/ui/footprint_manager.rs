//! Inspect local definitions and link targets without staging any changes.
use super::project_library::{List, Row};
use super::*;
use eda_engine::eco::footprints::{Owner, inspect};
use eda_model::Footprint;
use egui::{Key, Modifiers, vec2};
use std::hash::Hash;

#[derive(Default)]
pub(super) struct Dialog {
    revision: Option<ProjectRevision>,
    owners: Vec<Owner>,
    filter: String,
    left: List<usize>,
    right: List<Id>,
    models_focus: bool,
    checked: HashSet<usize>,
    message: String,
}

enum Action {
    Close,
    Probe(Id, Option<Id>, bool),
}

impl DesktopApp {
    pub(super) fn open_manager(&mut self) {
        let Some(mut state) = self.state.clone() else {
            return;
        };
        if let Some(full) = &self.documents.full_schematic {
            state.schematic.clone_from(full);
        }
        let owners = inspect(&state);
        let mut dialog = Dialog {
            owners,
            revision: self.revision,
            ..Default::default()
        };
        for (i, o) in dialog.owners.iter().enumerate() {
            if (self.tab == Tab::Pcb && o.board.is_some_and(|id| self.selection.ids.contains(&id)))
                || (self.tab.is_schematic()
                    && o.gates.iter().any(|g| {
                        self.selection.ids.contains(&g.source)
                            && self
                                .documents
                                .hierarchy
                                .compiled
                                .is_none_or(|id| g.channel == Some(id))
                    }))
            {
                dialog.left.selected.push(i);
            }
        }
        dialog.left.active = dialog.left.selected.first().copied();
        dialog.left.reveal = true;
        self.footprint_manager = Some(dialog);
    }
    pub(super) fn manager_dialog(&mut self, ctx: &egui::Context) {
        let (Some(mut dialog), Some(state)) = (self.footprint_manager.take(), self.state.as_ref())
        else {
            return;
        };
        if self.revision != dialog.revision {
            self.open_manager();
            if let Some(d) = &mut self.footprint_manager {
                d.left = Default::default();
                d.message = "Project changed · select again to validate".into();
            }
            return;
        }
        let popup = surface::dialog(ctx, "manager").show(ctx, |ui| dialog.contents(ui, state));
        if popup.should_close() {
            return;
        }
        match popup.inner {
            Some(Action::Close) => return,
            Some(Action::Probe(id, channel, schematic)) => {
                if self.snapshot_busy() {
                    dialog.message = "Finish or cancel the active editor command first".into();
                } else if let Err(message) = self.jump_to(Some(id), None, schematic) {
                    dialog.message = message.into();
                } else {
                    if schematic {
                        self.set_hierarchy_channel(channel);
                    }
                    self.reveal(PanelTab::Properties);
                    return;
                }
            }
            None => {}
        }
        self.footprint_manager = Some(dialog);
    }
}

fn table<K: Copy + Eq + Hash + Default>(
    ui: &mut egui::Ui,
    list: &mut List<K>,
    mut rows: Vec<Row<K>>,
    headers: &[&str],
    height: f32,
    focused: &mut bool,
) -> bool {
    list.compact = true;
    let keys = list.prepare(&mut rows);
    if *focused && !egui::Popup::is_any_open(ui.ctx()) {
        let mods = ui.input(|i| i.modifiers);
        if (mods.ctrl || mods.command) && ui.input(|i| i.key_pressed(Key::A)) {
            list.all(&keys);
        }
        for key in [Key::Home, Key::End, Key::ArrowDown, Key::ArrowUp] {
            if ui.input_mut(|i| i.consume_key(mods, key)) {
                list.navigate(&keys, key, mods);
            }
        }
    }
    let mut all = false;
    let mut validate = false;
    let mut clicked = false;
    list.table(ui, &rows, headers, height, |r, _| {
        if r.clicked() || r.secondary_clicked() {
            clicked = true;
        }
        r.context_menu(|ui| {
            if ui.button("Select All").clicked() {
                all = true;
                ui.close();
            }
            if ui.button("Validate").clicked() {
                validate = true;
                ui.close();
            }
        });
    });
    if all {
        list.all(&keys);
    }
    if clicked {
        *focused = true;
    }
    validate
}

/// Imported models can have distinct source IDs but identical editable
/// names. Repeated instances may even share both strings. Keep the UUID
/// visible in those cases, independent of sorting and library order.
pub(super) fn binding_labels(models: &[Footprint]) -> HashMap<Id, String> {
    let mut labels = HashMap::new();
    let mut counts = HashMap::<String, usize>::new();
    for f in models {
        let label = match f.details.kicad_id.as_deref() {
            Some(source) if source.rsplit(':').next() == Some(f.name.as_str()) => source.to_owned(),
            Some(source) => format!("{} · {source}", f.name),
            None => f.name.clone(),
        };
        *counts.entry(label.clone()).or_default() += 1;
        labels.insert(f.id, label);
    }
    for (id, label) in &mut labels {
        if counts[label] > 1 || label == "None" || label == "Missing footprint" {
            *label = format!("{label} · {id}");
        }
    }
    labels
}

fn model(s: &ProjectState, key: Id) -> Option<&Footprint> {
    s.footprints.footprints.iter().find(|f| f.id == key)
}
fn local(s: &ProjectState, id: Option<Id>) -> &str {
    id.map_or("Unbound", |id| model(s, id).map_or("Missing", |f| &f.name))
}
fn source(f: &Footprint) -> &str {
    f.details.kicad_id.as_deref().unwrap_or("Unknown origin")
}

impl Dialog {
    fn contents(&mut self, ui: &mut egui::Ui, s: &ProjectState) -> Option<Action> {
        let window = ui.ctx().content_rect().size();
        ui.set_width((window.x - 56.).clamp(250., 1140.));
        ui.set_max_height((window.y - 56.).clamp(160., 585.));
        ui.spacing_mut().item_spacing = vec2(5., 3.);
        let mut action = None;
        ui.horizontal(|ui| {
            ui.strong("Footprint Manager");
            ui.add(egui::Label::new(format!("– {}", s.manifest.name)).truncate());
        });
        ui.separator();
        let h = (window.y - 156.).clamp(300., 514.);
        egui::ScrollArea::vertical()
            .id_salt("contents")
            .max_height((window.y - 130.).max(100.))
            .show(ui, |ui| {
                ui.columns(2, |cols| {
                    let left = &mut cols[0];
                    left.strong(if self.models_focus {
                        "Component List"
                    } else {
                        "> Component List"
                    });
                    let search = left.add(
                        egui::TextEdit::singleline(&mut self.filter)
                            .desired_width(f32::INFINITY)
                            .hint_text("Filter designator, comment, model or sheet"),
                    );
                    let typing = search.has_focus();
                    let query = self.filter.trim().to_lowercase();
                    let mut rows = vec![];
                    let exact = self
                        .owners
                        .iter()
                        .any(|o| o.reference.to_lowercase() == query);
                    for (key, o) in self.owners.iter().enumerate() {
                        if exact && o.reference.to_lowercase() != query {
                            continue;
                        }
                        let gate = o.gates.first();
                        let cells = vec![
                            o.reference.clone(),
                            o.value.clone(),
                            local(s, o.current).into(),
                            gate.map_or_else(String::new, |g| g.symbol.clone()),
                            o.gates.len().to_string(),
                            gate.map_or_else(|| "PCB".into(), |g| g.sheet.clone()),
                        ];
                        if cells.iter().any(|v| v.to_lowercase().contains(&query))
                            || o.hint
                                .as_ref()
                                .is_some_and(|v| v.to_lowercase().contains(&query))
                        {
                            rows.push(Row {
                                key,
                                cells,
                                family: None,
                            });
                        }
                    }
                    let old = (self.left.active, self.left.selected.clone());
                    self.left
                        .retain(&rows.iter().map(|r| r.key).collect::<Vec<_>>());
                    left.label(format!(
                        "{} Components ({} Selected)",
                        rows.len(),
                        self.left.selected.len()
                    ));
                    if !typing {
                        if left.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowRight)) {
                            self.models_focus = true;
                        }
                        if left.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowLeft)) {
                            self.models_focus = false;
                        }
                    }
                    if typing && left.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown))
                    {
                        search.surrender_focus();
                        self.models_focus = false;
                        self.left.navigate(
                            &rows.iter().map(|r| r.key).collect::<Vec<_>>(),
                            Key::ArrowDown,
                            Modifiers::NONE,
                        );
                    }
                    let mut focus = !typing && !self.models_focus;
                    let mut validate = table(
                        left,
                        &mut self.left,
                        rows,
                        &[
                            "Designator",
                            "Comment",
                            "Current Footprint",
                            "Design Item ID",
                            "Parts",
                            "Sheet Name",
                        ],
                        h - 66.,
                        &mut focus,
                    );
                    if focus {
                        self.models_focus = false;
                    }
                    if old.0 != self.left.active || old.1 != self.left.selected {
                        self.right = Default::default();
                        self.models_focus = false;
                        self.checked.clear();
                        self.message.clear();
                    }
                    let right = &mut cols[1];
                    right.strong(if self.models_focus {
                        "> View Footprints"
                    } else {
                        "View Footprints"
                    });
                    let mut models = Vec::new();
                    let primary = self.left.active.map(|key| &self.owners[key]);
                    let mut seen = HashSet::new();
                    for id in primary
                        .into_iter()
                        .chain(self.left.selected.iter().map(|&i| &self.owners[i]))
                        .flat_map(Owner::models)
                    {
                        if !seen.insert(id) {
                            continue;
                        }
                        let current = primary.is_some_and(|o| o.current == Some(id));
                        let all = self
                            .left
                            .selected
                            .iter()
                            .all(|&i| self.owners[i].current == Some(id));
                        let library = model(s, id)
                            .and_then(|f| source(f).split_once(':'))
                            .map_or("—", |(lib, _)| lib);
                        models.push(Row {
                            key: id,
                            cells: vec![
                                local(s, Some(id)).into(),
                                if current { "Yes" } else { "—" }.into(),
                                if all { "Yes" } else { "—" }.into(),
                                library.into(),
                                "Not Validated".into(),
                            ],
                            family: None,
                        });
                    }
                    if self.right.active.is_none()
                        && let Some(first) = models.first()
                    {
                        self.right
                            .click(first.key, &[first.key], Modifiers::NONE, false);
                    }
                    right.label(format!(
                        "{} Footprints ({} Selected)",
                        models.len(),
                        self.right.selected.len()
                    ));
                    let mut focus = !typing && self.models_focus;
                    validate |= table(
                        right,
                        &mut self.right,
                        models,
                        &[
                            "Footprint",
                            "Current",
                            "In All Parts",
                            "PCB Library",
                            "Found In",
                        ],
                        h * 0.29,
                        &mut focus,
                    );
                    if focus {
                        self.models_focus = true;
                    }
                    right.horizontal_wrapped(|ui| {
                        validate |= ui
                            .add_enabled(primary.is_some(), egui::Button::new("Validate"))
                            .on_hover_text(
                                "Check local models and pin maps for selected components",
                            )
                            .clicked();
                        if let Some(o) = primary {
                            if let Some(g) = o.gates.first()
                                && ui.button("Properties…").clicked()
                            {
                                action = Some(Action::Probe(g.source, None, true));
                            }
                            if let Some(id) = o.board
                                && ui.button("Show PCB").clicked()
                            {
                                action = Some(Action::Probe(id, None, false));
                            }
                        }
                    });
                    if validate {
                        self.checked = self.left.selected.iter().copied().collect();
                        self.message.clear();
                    }
                    let fp = self.right.active.and_then(|id| model(s, id));
                    preview(right, fp, h * 0.26);
                    egui::ScrollArea::vertical()
                        .id_salt((
                            "inspection",
                            self.left.active,
                            self.right.active,
                            self.checked.len(),
                        ))
                        .max_height(h * 0.45 - 80.)
                        .auto_shrink([false, false])
                        .show(right, |ui| {
                            let Some(o) = primary else {
                                ui.weak("Select components to inspect their local footprints.");
                                return;
                            };
                            if !self.checked.is_empty() {
                                let count = self
                                    .checked
                                    .iter()
                                    .filter(|&&i| !self.owners[i].issues.is_empty())
                                    .count();
                                ui.strong(format!(
                                    "Local validation · {} selected · {count} with issues",
                                    self.checked.len()
                                ));
                                for &i in &self.left.selected {
                                    let row = &self.owners[i];
                                    if row.issues.is_empty() {
                                        ui.label(format!(
                                            "{} · {} · {}",
                                            row.reference,
                                            if row.gates.is_empty() {
                                                "Local model found"
                                            } else {
                                                "Local model and pin map OK"
                                            },
                                            row.board_status
                                        ));
                                    } else {
                                        for issue in &row.issues {
                                            ui.colored_label(
                                                ui.visuals().warn_fg_color,
                                                format!("{} · {issue}", row.reference),
                                            );
                                        }
                                    }
                                }
                            }
                            ui.strong(format!("{} · {}", o.reference, o.board_status));
                            ui.label(format!(
                                "Schematic hint · {}",
                                o.hint
                                    .as_deref()
                                    .filter(|h| !h.is_empty())
                                    .unwrap_or("None")
                            ));
                            ui.label(format!("Current · {}", local(s, o.current)));
                            if o.board.is_some() {
                                let model = o.installed.and_then(|id| model(s, id));
                                ui.label(format!(
                                    "PCB {} · {}",
                                    o.board_reference,
                                    model.map_or("Missing", |f| f
                                        .details
                                        .kicad_id
                                        .as_deref()
                                        .unwrap_or(&f.name))
                                ));
                                if model.is_some_and(|f| f.details.kicad_id.is_none()) {
                                    ui.label("Original PCB library identity unavailable");
                                } else if o.hint.as_deref().is_some_and(|hint| {
                                    !hint.is_empty() && model.is_some_and(|f| source(f) != hint)
                                }) {
                                    ui.label(
                                        "Different source names · PCB retains its embedded model",
                                    );
                                }
                            }
                            for g in &o.gates {
                                if ui.link(format!("{} · {}", g.sheet, g.symbol)).clicked() {
                                    action = Some(Action::Probe(g.source, g.channel, true));
                                }
                                ui.label(format!("Pin / Pad   {}", g.mapping));
                            }
                            if let Some(f) = fp {
                                ui.separator();
                                ui.strong(format!("Preview · {} · {} pads", f.name, f.pads.len()));
                                ui.label(format!(
                                    "Project PCB library · {}\nSource · {} · Not Validated",
                                    f.id,
                                    source(f)
                                ));
                                if let Some(units) = &f.details.units {
                                    ui.label(format!("Footprint units · {}", units.len()));
                                    for unit in units {
                                        ui.label(format!(
                                            "{} · {}",
                                            unit.name,
                                            unit.pins.join(", ")
                                        ));
                                    }
                                }
                                for issue in f.unit_issues() {
                                    ui.colored_label(ui.visuals().warn_fg_color, issue);
                                }
                            }
                        });
                });
            });
        ui.separator();
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 22.),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                if ui.button("Close").clicked() {
                    action = Some(Action::Close);
                }
                if self.message.is_empty() {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                "Local inspection only · use Properties and ECO for changes",
                            )
                            .weak(),
                        )
                        .truncate(),
                    );
                } else {
                    ui.colored_label(ui.visuals().warn_fg_color, &self.message);
                }
            },
        );
        action
    }
}

fn preview(ui: &mut egui::Ui, model: Option<&Footprint>, height: f32) {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0., Color32::BLACK);
    let Some(f) = model else {
        return;
    };
    response.on_hover_text(format!("{} · project footprint, top view", source(f)));
    let lands = f
        .pads
        .iter()
        .map(|p| {
            (
                p,
                eda_engine::geometry::placed_land(p, p.position.into(), 0, false).outline(24),
            )
        })
        .collect::<Vec<_>>();
    let mut bounds = Rect::NOTHING;
    for q in lands.iter().flat_map(|(_, path)| path) {
        bounds.extend_with(egui::pos2(q.x as f32, q.y as f32));
    }
    for p in f
        .legend
        .iter()
        .flat_map(|g| &g.vertices)
        .chain(f.details.top_legend.iter().flat_map(|g| &g.vertices))
        .chain(f.details.copper.iter().flat_map(|r| &r.outline.vertices))
    {
        bounds.extend_with(egui::pos2(p.x as f32, p.y as f32));
    }
    for h in &f.holes {
        bounds = bounds.union(Rect::from_center_size(
            egui::pos2(h.position.x as f32, h.position.y as f32),
            Vec2::splat(h.diameter as f32),
        ));
    }
    if !bounds.is_positive() {
        return;
    }
    let scale =
        ((rect.width() - 18.) / bounds.width()).min((rect.height() - 18.) / bounds.height());
    let screen = |p: Point| {
        rect.center()
            + vec2(
                p.x as f32 - bounds.center().x,
                bounds.center().y - p.y as f32,
            ) * scale
    };
    let red = Color32::from_rgb(215, 26, 35);
    super::super::library::draw_details(
        &painter,
        f,
        screen,
        scale,
        Some(red),
        Some(Color32::YELLOW),
    );
    for line in &f.legend {
        painter.add(egui::Shape::line(
            line.vertices.iter().copied().map(screen).collect(),
            Stroke::new((line.width as f32 * scale).max(1.), Color32::YELLOW),
        ));
    }
    for h in &f.holes {
        painter.circle_stroke(
            screen(h.position),
            h.diameter as f32 * scale * 0.5,
            (1., Color32::GRAY),
        );
    }
    for (p, outline) in lands {
        let path = outline
            .iter()
            .map(|q| screen(Point::new(q.x.round() as i64, q.y.round() as i64)))
            .collect();
        painter.add(egui::Shape::convex_polygon(
            path,
            red,
            Stroke::new(1., Color32::from_rgb(244, 30, 197)),
        ));
        if f.details.slots.iter().any(|slot| slot.pad == p.id) {
            super::super::library::draw_slot(&painter, f, p, screen, scale);
        } else if p.drill > 0 {
            painter.circle_filled(
                screen(p.position),
                p.drill as f32 * scale * 0.5,
                Color32::BLACK,
            );
        }
        let size = p.width.min(p.height) as f32 * scale;
        if size >= 8. {
            painter.text(
                screen(p.position),
                egui::Align2::CENTER_CENTER,
                &p.number,
                egui::FontId::proportional((size * 0.65).min(14.)),
                Color32::WHITE,
            );
        }
    }
}

#[test]
fn footprint_manager_navigation_and_filtering_are_read_only() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/kicad_rules/Dual.kicad_pro");
    let (state, _) = eda_engine::kicad_project::convert_project(&path).unwrap();
    let mut d = Dialog {
        owners: inspect(&state),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let frame = |dialog: &mut Dialog, size: Vec2, key: Option<Key>| {
        let mut bounds = Rect::NOTHING;
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let events = key
            .into_iter()
            .map(|key| egui::Event::Key {
                key,
                pressed: true,
                physical_key: None,
                repeat: false,
                modifiers: Modifiers::NONE,
            })
            .collect();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |root| {
                let response = surface::dialog(root.ctx(), "manager")
                    .show(root.ctx(), |ui| dialog.contents(ui, &state));
                bounds = response.response.rect;
                assert!(response.inner.is_none());
            },
        );
        output.textures_delta.clear();
        (screen, bounds)
    };
    let wide = vec2(1260., 740.);
    frame(&mut d, wide, None);
    frame(&mut d, wide, Some(Key::Enter));
    assert!(d.left.selected.is_empty());
    frame(&mut d, wide, Some(Key::ArrowDown));
    assert_eq!(d.left.active, Some(0));
    assert_eq!(d.right.active, d.owners[0].current);
    d.left.all(&[0, 1]);
    frame(&mut d, wide, None);
    d.checked.extend([0, 1]);
    d.filter = "D2".into();
    let narrow = vec2(680., 468.);
    frame(&mut d, narrow, None);
    let (screen, bounds) = frame(&mut d, narrow, None);
    assert!(screen.contains_rect(bounds), "{bounds:?}");
    assert_eq!(d.left.selected, [1]);
    assert_eq!(d.right.active, d.owners[1].current);
    assert!(d.checked.is_empty());
    d.filter = "no matching part".into();
    frame(&mut d, narrow, None);
    assert!(d.left.active.is_none() && d.right.active.is_none());
    assert!(d.right.selected.is_empty());
}

#[test]
fn binding_labels_distinguish_aliases_renames_and_identical_sources() {
    let mut models = eda_engine::fixture::power_io().footprints.footprints;
    models.truncate(3);
    for f in &mut models {
        f.name = "Pair".into();
        f.details.kicad_id = Some("Other:Pair".into());
    }
    models[0].details.kicad_id = Some("Audit:Pair".into());
    let labels = binding_labels(&models[..2]);
    assert_eq!(labels[&models[0].id], "Audit:Pair");
    assert_eq!(labels[&models[1].id], "Other:Pair");
    let labels = binding_labels(&models);
    assert_ne!(labels[&models[1].id], labels[&models[2].id]);
    models.reverse();
    assert_eq!(labels, binding_labels(&models));
    models[0].name = "Revised".into();
    assert_eq!(
        binding_labels(&models)[&models[0].id],
        "Revised · Other:Pair"
    );
}

#[test]
fn binding_controls_scroll_above_delete_in_short_properties_panel() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("short.cfproj");
    let state = eda_engine::fixture::power_io();
    eda_format::project_io::save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    app.select_tab(Tab::Schematic);
    app.selection
        .replace(Some(state.schematic.components[0].id));
    let ctx = egui::Context::default();
    let mut frame = || {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 600.))),
                ..Default::default()
            },
            |root| {
                root.set_width(264.);
                egui::ScrollArea::both()
                    .max_height(470.)
                    .stick_to_bottom(true)
                    .show(root, |ui| {
                        ui.set_max_width(264.);
                        ui.set_max_height(470.);
                        app.properties(ui);
                    });
            },
        );
        out.textures_delta.clear();
        out.shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t) if s.clip_rect.contains(t.pos) => {
                    Some((t.galley.text().to_owned(), t.pos.y))
                }
                _ => None,
            })
            .collect::<HashMap<_, _>>()
    };
    frame();
    frame();
    let labels = frame();
    let y = |name: &str| {
        labels
            .get(name)
            .copied()
            .unwrap_or_else(|| panic!("Missing {name} in {labels:?}"))
    };
    assert!(y("Footprint") + 20. < y("Apply Properties"));
    assert!(y("Apply Properties") + 40. < y("Delete Component"));
}
