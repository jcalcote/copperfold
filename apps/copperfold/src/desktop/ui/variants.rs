use super::*;
use crate::desktop::surface;
mod grid;
mod interaction;
use eda_engine::variants::{self as population, GroupEdit, Row, VariationEdit, sorted};
use eda_model::project::AssemblyVariant;
use eda_model::project::{GroupSource, PartVariation, VariantGroup};

pub(super) const BASE: &str = "[No Variations]";

#[derive(Default)]
pub(super) struct Manager {
    pub open: bool,
    project_key: Option<f64>,
    pub active: Option<Id>,
    comparison: Option<Id>,
    differences: bool,
    editor_scope: Option<HashSet<Id>>,
    filter: String,
    selected: HashSet<Id>,
    group_mode: bool,
    group: Option<Id>,
    option: Option<Id>,
    collapsed: HashSet<Id>,
    anchor: Option<Id>,
    pending: Option<(Command, String)>,
    naming: Option<(GroupEdit, String)>,
    parameter: String,
    value: String,
    expanded: bool,
    choosing: Option<Id>,
    placing: bool,
    remembered: Option<(Id, Option<Id>)>,
    revision: Option<ProjectRevision>,
    transactions: HashSet<Id>,
    form: Option<Form>,
    message: String,
}
impl Manager {
    pub(super) fn owns(&self, id: Id) -> bool {
        self.transactions.contains(&id)
    }
    pub(super) fn track_edit(&mut self, id: Id) {
        self.transactions.insert(id);
    }
    fn clear_drafts(&mut self) {
        self.pending = None;
        self.naming = None;
        self.choosing = None;
        self.form = None;
        self.placing = false;
        self.value.clear();
        self.parameter.clear();
    }
    pub(super) fn open_all(&mut self) {
        self.clear_drafts();
        self.editor_scope = None;
        self.group_mode = false;
        self.open = true;
        self.filter.clear();
        self.selected.clear();
        self.message.clear();
    }
    fn location(project: Id) -> Option<std::path::PathBuf> {
        Some(
            preferences::Preferences::path()
                .ok()?
                .with_file_name(format!("variant-{project}.txt")),
        )
    }
    fn remember(&mut self, project: Id) {
        let current = (project, self.active);
        if self.remembered == Some(current) {
            return;
        }
        if let Some(path) = Self::location(project) {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) =
                std::fs::write(path, self.active.map(|v| v.to_string()).unwrap_or_default())
            {
                self.message = format!("Cannot remember variant · {e}");
            }
        }
        self.remembered = Some(current);
    }
    pub(super) fn refresh(&mut self, s: &ProjectState, revision: Option<ProjectRevision>) {
        if self.remembered.is_none_or(|(id, _)| id != s.manifest.id) {
            self.active = Self::location(s.manifest.id)
                .and_then(|path| std::fs::read_to_string(path).ok())
                .and_then(|v| v.parse().ok());
            self.remembered = Some((s.manifest.id, self.active));
        }
        if self.revision != revision {
            if self.open
                && (self.form.is_some()
                    || self.pending.is_some()
                    || self.naming.is_some()
                    || self.choosing.is_some()
                    || !self.value.is_empty())
            {
                self.message =
                    "Design changed · drafts discarded. Review the current values.".into();
            }
            self.clear_drafts();
            self.revision = revision;
        }
        self.active = self
            .active
            .filter(|id| s.manifest.variants.contains_key(id));
        self.comparison = self
            .comparison
            .filter(|id| s.manifest.variants.contains_key(id));
        self.group = self
            .group
            .filter(|id| s.manifest.variant_groups.contains_key(id));
        if !self.selected.is_empty() {
            let available: HashSet<_> = population::rows(s).into_iter().map(|r| r.id).collect();
            self.selected.retain(|id| available.contains(id));
        }
    }
}
enum Action {
    Add,
    Copy(Id),
    Edit(Id),
    Delete(Id),
}
struct Form {
    action: Action,
    name: String,
    description: String,
    original: Option<(String, String)>,
}

fn name(s: &ProjectState, id: Option<Id>) -> &str {
    id.map_or(BASE, |id| {
        s.manifest
            .variants
            .get(&id)
            .map_or("Missing variant", |v| v.name.as_str())
    })
}
pub(super) fn choice(ui: &mut egui::Ui, s: &ProjectState, key: &str, id: &mut Option<Id>) {
    egui::ComboBox::from_id_salt(key)
        .selected_text(name(s, *id))
        .show_ui(ui, |ui| {
            ui.selectable_value(id, None, BASE);
            for (key, v) in sorted(s) {
                ui.selectable_value(id, Some(key), &v.name);
            }
        });
}
pub(super) fn mark_absent(p: &egui::Painter, rect: Rect) {
    let stroke = Stroke::new(2., Color32::from_rgb(206, 60, 69));
    p.line_segment([rect.left_top(), rect.right_bottom()], stroke);
    p.line_segment([rect.left_bottom(), rect.right_top()], stroke);
}
impl DesktopApp {
    pub(super) fn variant_keys(&mut self, ui: &egui::Ui) {
        let prefix = &mut self.variants.project_key;
        if ui.ctx().egui_wants_keyboard_input()
            || egui::Popup::is_any_open(ui.ctx())
            || self.tool != Tool::Select
            || self.tab.job_id().is_none()
            || self.variants.open
        {
            *prefix = None;
            return;
        }
        let now = ui.input(|i| i.time);
        if free::exact_key(ui, egui::Key::C, |m| m.is_none()) {
            *prefix = Some(now);
        }
        if prefix.is_some_and(|t| now - t < 2.) {
            if free::exact_key(ui, egui::Key::V, |m| m.is_none()) {
                *prefix = None;
                self.variants.open_all();
                self.show_owner();
            } else if ui.input(|i| {
                i.pointer.any_pressed()
                    || i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
            }) {
                *prefix = None;
            }
        }
    }

    pub(super) fn component_variant_menu(&mut self, ui: &mut egui::Ui) {
        let sources = self.selected_occurrences();
        if ui
            .add_enabled(
                !sources.is_empty(),
                egui::Button::new("Selected Component Variations…"),
            )
            .clicked()
        {
            self.show_variations(sources);
            ui.close();
        }
    }

    pub(super) fn variant_project_tree(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &self.state else {
            return;
        };
        let mut raise = false;
        if s.manifest.variants.is_empty() {
            return;
        }
        project_row::folder(
            ui,
            "Variants",
            "",
            self.preferences.files.expansion == 3,
            |ui| {
                let previous = self.variants.active;
                let mut entry = |id, label: &str, description: &str| {
                    let current = previous == id;
                    let r = project_row::indent(ui, id, |ui| {
                        project_row::Row {
                            kind: "Variant",
                            name: label,
                            strong: current,
                            ..Default::default()
                        }
                        .show(ui, ui.make_persistent_id("variant"))
                    })
                    .on_hover_text(description);
                    if r.clicked() || r.double_clicked() {
                        self.variants.active = id;
                    }
                    r.context_menu(|ui| {
                        if ui.button("Set as current").clicked() {
                            self.variants.active = id;
                            ui.close();
                        }
                    });
                };
                entry(None, BASE, "Base design");
                for (id, v) in sorted(s) {
                    entry(Some(id), &v.name, &v.description);
                }
                if previous != self.variants.active {
                    self.variants.form = None;
                    self.variants.message.clear();
                    self.variants.clear_drafts();
                }
                if ui.button("Variant Management…").clicked() {
                    self.variants.open_all();
                    raise = true;
                }
            },
        );
        if raise {
            self.show_owner();
        }
    }
    pub(super) fn variant_manager(&mut self, ctx: &egui::Context) {
        if let Some(s) = &self.state {
            self.variants.remember(s.manifest.id);
        }
        if !self.variants.open {
            return;
        }
        let Some(s) = &self.state else {
            return;
        };
        let mut project = s.clone();
        if let Some(schematic) = &self.documents.full_schematic {
            project.schematic = schematic.clone();
        }
        let s = &project;
        let m = &mut self.variants;
        let mut open = true;
        let mut command = None;
        let mut select_created = None;
        let mut locate = None;
        let targets = population::rows(s);
        surface::tool("Variant Management")
            .open(&mut open)
            .default_size(egui::vec2(925., 510.))
            .min_width(310.)
            .min_height(245.)
            .scroll([true, true])
            .show(ctx, |ui| {
                let previous = m.active;
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) && !egui::Popup::is_any_open(ctx)
                {
                    m.clear_drafts();
                    m.message.clear();
                }
                if !m.message.is_empty() {
                    ui.colored_label(Color32::from_rgb(247, 155, 99), &m.message);
                }
                if m.confirm(ui, &mut command) {
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    let before = m.group_mode;
                    ui.selectable_value(
                        &mut m.group_mode,
                        false,
                        format!("Variants  {}", s.manifest.variants.len()),
                    );
                    ui.selectable_value(
                        &mut m.group_mode,
                        true,
                        format!("Groups  {}", s.manifest.variant_groups.len()),
                    );
                    if before != m.group_mode {
                        m.selected.clear();
                        m.filter.clear();
                        m.clear_drafts();
                        m.editor_scope = None;
                        m.message.clear();
                        m.differences = false;
                    }
                    ui.checkbox(&mut m.differences, "Changed Only");
                    ui.add(
                        egui::TextEdit::singleline(&mut m.filter)
                            .desired_width(156.)
                            .hint_text("Search"),
                    );
                    if self.documents.dirty.contains(&s.manifest.id) {
                        ui.strong("* Unsaved · Ctrl+S");
                    }
                });
                if m.group_mode {
                    m.groups(ui, s, &targets, &mut command, &mut locate);
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    choice(ui, s, "edit_variant", &mut m.active);
                    if ui.button("Add Variant").clicked() {
                        m.form = Some(Form {
                            action: Action::Add,
                            name: String::new(),
                            description: String::new(),
                            original: None,
                        });
                    }
                    if let Some(id) = m.active
                        && let Some(v) = s.manifest.variants.get(&id)
                    {
                        for (label, action) in [
                            ("Copy", Action::Copy(id)),
                            ("Edit", Action::Edit(id)),
                            ("Delete", Action::Delete(id)),
                        ] {
                            if ui.button(label).clicked() {
                                let name = if matches!(action, Action::Copy(_)) {
                                    format!("{} copy", v.name)
                                } else {
                                    v.name.clone()
                                };
                                m.form = Some(Form {
                                    action,
                                    name,
                                    description: v.description.clone(),
                                    original: Some((v.name.clone(), v.description.clone())),
                                });
                            }
                        }
                    }
                });
                if previous != m.active {
                    m.form = None;
                    m.selected = m.editor_scope.clone().unwrap_or_default();
                    m.clear_drafts();
                    m.message.clear();
                }

                if let Some(form) = &mut m.form {
                    let deleting = matches!(form.action, Action::Delete(_));
                    let stale = match form.action {
                        Action::Delete(id) | Action::Edit(id) => {
                            s.manifest.variants.get(&id).is_none_or(|v| {
                                form.original.as_ref()
                                    != Some(&(v.name.clone(), v.description.clone()))
                            })
                        }
                        _ => false,
                    };
                    if deleting {
                        ui.label(format!("Delete assembly variant “{}”?", form.name));
                    } else {
                        ui.vertical(|ui| {
                            ui.label("Name");
                            ui.add(egui::TextEdit::singleline(&mut form.name).desired_width(260.));
                            ui.label("Description");
                            ui.add(
                                egui::TextEdit::singleline(&mut form.description)
                                    .desired_width(260.),
                            );
                        });
                    }
                    if stale {
                        ui.label("This variant changed. Cancel and reopen its details.");
                    }
                    let mut cancel = false;
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                !stale && !form.name.trim().is_empty(),
                                egui::Button::new(if deleting {
                                    "Confirm deletion"
                                } else {
                                    "Save Variant"
                                }),
                            )
                            .clicked()
                        {
                            let name = form.name.trim().to_owned();
                            let description = form.description.clone();
                            command = Some(match form.action {
                                Action::Add | Action::Copy(_) => {
                                    select_created = Some(name.clone());
                                    Command::CreateVariant {
                                        name,
                                        description,
                                        copy_from: if let Action::Copy(id) = form.action {
                                            Some(id)
                                        } else {
                                            None
                                        },
                                    }
                                }
                                Action::Edit(id) => Command::EditVariant {
                                    variant_id: id,
                                    name,
                                    description,
                                },
                                Action::Delete(id) => Command::DeleteVariant { variant_id: id },
                            });
                        }
                        cancel = ui.button("Cancel").clicked();
                    });
                    if cancel {
                        m.form = None;
                        m.message.clear();
                    }
                    return;
                }
                ui.weak(format!(
                    "Output Job selection · {}   |   Ctrl+S saves the project",
                    name(s, s.output_job.variant_id)
                ));
                let current = m.active.and_then(|id| s.manifest.variants.get(&id));
                if let Some(v) = current
                    && !v.description.is_empty()
                {
                    ui.label(&v.description);
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label("Compare with");
                    choice(ui, s, "compare_variant", &mut m.comparison);
                });
                if let (Some(variant_id), Some(v)) = (m.active, current) {
                    let mut enabled = v.vary_paste;
                    if ui
                        .checkbox(&mut enabled, "Allow variation for paste mask")
                        .on_hover_text(
                            "Omit stencil openings on Not Fitted components for this variant",
                        )
                        .changed()
                    {
                        command = Some(Command::SetVariantPaste {
                            variant_id,
                            enabled,
                        });
                    }
                }
                m.grid(ui, s, &targets, &mut command, &mut locate);
            });
        self.variants.open = open;
        if !open {
            self.variants.clear_drafts();
        }
        if let Some(command) = command {
            let created_group = match &command {
                Command::EditVariantGroup { edit } => match edit.as_ref() {
                    GroupEdit::Add { name, .. } => Some((None, name.clone())),
                    GroupEdit::AddOption { group, name, .. } => Some((Some(*group), name.clone())),
                    _ => None,
                },
                _ => None,
            };
            if self.execute_result(command) {
                self.variants.form = None;
                self.variants.message.clear();
                if let Some(created) = select_created {
                    self.variants.active = self.state.as_ref().and_then(|s| {
                        s.manifest
                            .variants
                            .iter()
                            .find(|(_, v)| v.name == created)
                            .map(|(id, _)| *id)
                    });
                }
                self.variants.clear_drafts();
                if let Some((group, name)) = created_group
                    && let Some(s) = &self.state
                {
                    if let Some(group) = group {
                        self.variants.option = s.manifest.variant_groups[&group]
                            .options
                            .iter()
                            .find_map(|(id, o)| (o.name == name.trim()).then_some(*id));
                    } else {
                        self.variants.group = s
                            .manifest
                            .variant_groups
                            .iter()
                            .find_map(|(id, g)| (g.name == name.trim()).then_some(*id));
                        self.variants.option = None;
                    }
                    self.variants.selected.clear();
                }
            } else {
                self.variants.message = self.status.clone();
            }
        }
        if let Some((target, schematic)) = locate
            && let Some(r) = targets.iter().find(|r| r.id == target)
        {
            let id = if schematic {
                Some(r.source_id)
            } else {
                s.pcb
                    .components
                    .iter()
                    .find(|p| p.source_component_id == target)
                    .map(|p| p.id)
            };
            if let Some(id) = id {
                match self.jump_to(Some(id), None, schematic) {
                    Ok(()) => {
                        if schematic {
                            self.set_hierarchy_channel(r.tab);
                        }
                        self.variants.open = false;
                    }
                    Err(e) => self.variants.message = e.into(),
                }
            }
        }
    }

    pub(super) fn job_variant(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        let mut choice_id = s.output_job.variant_id;
        ui.horizontal(|ui| {
            ui.label("Assembly variant");
            choice(ui, s, "job_variant", &mut choice_id);
        });
        if choice_id != s.output_job.variant_id {
            self.execute(Command::SetOutputVariant {
                variant_id: choice_id,
            });
        }
        if let Some(id) = s.output_job.variant_id {
            if let Some(v) = s.manifest.variants.get(&id) {
                if v.vary_paste {
                    ui.label("Paste mask excludes Not Fitted components.");
                }
                if eda_engine::variants::physical_output_requested(s, v) {
                    for message in eda_engine::variants::placement_problems(s, v) {
                        ui.colored_label(Color32::DARK_RED, message);
                    }
                }
            } else {
                ui.label(
                    "Selected variant is missing. Choose an available variant before generation.",
                );
            }
        }
    }
}
