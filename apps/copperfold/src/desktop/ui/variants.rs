use super::*;
use crate::desktop::surface;
use eda_engine::variants::{VariationEdit, effective, sorted};
use eda_model::project::AssemblyVariant;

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
    comment: String,
    mixed_comments: bool,
    form: Option<Form>,
    message: String,
}
impl Manager {
    fn load_comment(&mut self, s: &ProjectState) {
        let variant = self.active.and_then(|id| s.manifest.variants.get(&id));
        let mut values = s
            .schematic
            .components
            .iter()
            .filter(|p| self.selected.contains(&p.id))
            .map(|p| effective(variant, p.physical_id(), &p.value).1);
        let first = values.next().unwrap_or_default();
        self.mixed_comments = values.any(|v| v != first);
        self.comment = if self.mixed_comments {
            String::new()
        } else {
            first.into()
        };
    }

    pub(super) fn open_all(&mut self) {
        self.editor_scope = None;
        self.open = true;
    }

    pub(super) fn refresh(&mut self, s: &ProjectState) {
        if self
            .active
            .is_some_and(|id| !s.manifest.variants.contains_key(&id))
        {
            self.active = None;
            self.form = None;
            self.selected.clear();
        }
        if self
            .comparison
            .is_some_and(|id| !s.manifest.variants.contains_key(&id))
        {
            self.comparison = None;
        }
        if !self.selected.is_empty() {
            let available: HashSet<_> = s.schematic.components.iter().map(|p| p.id).collect();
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
fn mark(p: &egui::Painter, rect: Rect) {
    let stroke = Stroke::new(2., Color32::from_rgb(206, 60, 69));
    p.line_segment([rect.left_top(), rect.right_bottom()], stroke);
    p.line_segment([rect.left_bottom(), rect.right_top()], stroke);
}
pub(super) fn mark_absent(
    p: &egui::Painter,
    rect: Rect,
    variant: Option<&AssemblyVariant>,
    source: Id,
) {
    if variant
        .and_then(|v| v.parts.get(&source))
        .is_some_and(|p| p.not_fitted)
    {
        mark(p, rect);
    }
}

impl DesktopApp {
    pub(super) fn variant_keys(&mut self, ui: &egui::Ui) {
        let prefix = &mut self.variants.project_key;
        if ui.ctx().egui_wants_keyboard_input()
            || egui::Popup::is_any_open(ui.ctx())
            || self.tool != Tool::Select
            || !(self.tab.is_design() || self.tab == Tab::OutputJob)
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
        let Some(s) = self.state.as_ref() else {
            return;
        };
        let sources: HashSet<_> = match self.tab {
            Tab::Schematic | Tab::Child(_) => s
                .schematic
                .components
                .iter()
                .filter(|p| self.selection.contains(p.id))
                .map(|p| p.id)
                .collect(),
            Tab::Pcb => s
                .pcb
                .components
                .iter()
                .filter(|p| self.selection.contains(p.id))
                .filter_map(|p| {
                    s.schematic
                        .components
                        .iter()
                        .find(|c| c.physical_id() == p.source_component_id)
                        .map(|c| c.id)
                })
                .collect(),
            Tab::Symbols
            | Tab::Footprints
            | Tab::Stackup
            | Tab::Bom
            | Tab::OutputJob
            | Tab::Drawing(_) => HashSet::new(),
        };
        if ui
            .add_enabled(
                !sources.is_empty(),
                egui::Button::new("Selected Component Variations…"),
            )
            .clicked()
        {
            let m = &mut self.variants;
            m.editor_scope = Some(sources.clone());
            m.selected = sources;
            m.filter.clear();
            m.load_comment(s);
            m.differences = false;
            m.form = None;
            m.open = true;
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
                    self.variants.load_comment(s);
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
        surface::tool("Variant Management")
            .open(&mut open)
            .default_width(680.)
            .show(ctx, |ui| {
                let previous = m.active;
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
                    m.load_comment(s);
                    m.message.clear();
                }
                if !m.message.is_empty() {
                    ui.label(&m.message);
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
                        egui::Grid::new("variant_identity").show(ui, |ui| {
                            ui.label("Name");
                            ui.add(egui::TextEdit::singleline(&mut form.name).desired_width(260.));
                            ui.end_row();
                            ui.label("Description");
                            ui.add(
                                egui::TextEdit::singleline(&mut form.description)
                                    .desired_width(260.),
                            );
                            ui.end_row();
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
                ui.weak("Component and paste edits apply immediately · Ctrl+S saves the project");
                let current = m.active.and_then(|id| s.manifest.variants.get(&id));
                if let Some(v) = current
                    && !v.description.is_empty()
                {
                    ui.label(&v.description);
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label("Compare with");
                    choice(ui, s, "compare_variant", &mut m.comparison);
                    ui.checkbox(&mut m.differences, "Differences only");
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
                let comparison = m.comparison.and_then(|id| s.manifest.variants.get(&id));
                ui.add(
                    egui::TextEdit::singleline(&mut m.filter)
                        .hint_text("Filter designators or comments"),
                );
                if let Some(scope) = &m.editor_scope {
                    let mut show_all = false;
                    ui.horizontal(|ui| {
                        ui.label(format!("Drawing selection ({})", scope.len()));
                        show_all = ui.button("Show all components").clicked();
                    });
                    if show_all {
                        m.editor_scope = None;
                    }
                }
                let query = m.filter.trim().to_lowercase();
                let mut seen = HashSet::new();
                let alternate=|v:Option<&AssemblyVariant>,id:Id|v.and_then(|v|v.parts.get(&id)).and_then(|p|p.alternate.clone());
                if let (Some(variant_id),Some(v))=(m.active,current){
                    for (&id,part) in &v.parts{
                        if !s.schematic.components.iter().any(|c|c.physical_id()==id) && ui.button(format!("{} · missing source · Reset to Base",part.alternate.as_ref().map_or_else(||id.to_string(), |a|a.source.clone()))).clicked(){
                            command=Some(Command::VaryComponents{variant_id,component_ids:vec![id],change:VariationEdit::Reset});
                        }
                    }
                }
                let mut rows: Vec<_> = s
                    .schematic
                    .components
                    .iter()
                    .filter(|p| {
                        m.editor_scope
                            .as_ref()
                            .is_none_or(|scope| scope.contains(&p.id))
                    })
                    .filter(|p| seen.insert(p.physical_id()))
                    .filter_map(|p| {
                        let mut actual = effective(current, p.physical_id(), &p.value);
                        let mut compare = effective(comparison, p.physical_id(), &p.value);
                        if p.part_options.dnp{actual.0=false;compare.0=false;}
                        ((!m.differences || actual != compare || alternate(current,p.physical_id())!=alternate(comparison,p.physical_id()))
                            && [p.designator.as_str(), actual.1, compare.1]
                                .iter()
                                .any(|v| v.to_lowercase().contains(&query)))
                        .then_some((p, actual, compare))
                    })
                    .collect();
                rows.sort_by_key(|r| (&r.0.designator, r.0.id));
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "{} shown · {} selected",
                        rows.len(),
                        m.selected.len()
                    ));
                    if ui.button("Select shown").clicked() {
                        m.selected = rows.iter().map(|r| r.0.id).collect();
                        m.load_comment(s);
                    }
                    if ui.button("Copy Comparison").clicked() {
                        let mut table = String::from(
                            "Designator\tAssembly\tComment\tCompared assembly\tCompared comment\n",
                        );
                        let clean = |v: &str| v.replace(['\t', '\n', '\r'], " ");
                        for (p, (fit, value), (other, compared)) in &rows {
                            use std::fmt::Write;
                            writeln!(
                                table,
                                "{}\t{}\t{}\t{}\t{}",
                                clean(&p.designator),
                                if *fit { "Fitted" } else { "Not Fitted" },
                                clean(value),
                                if *other { "Fitted" } else { "Not Fitted" },
                                clean(compared)
                            )
                            .unwrap();
                        }
                        ui.ctx().copy_text(table);
                    }
                    if ui.button("Clear selection").clicked() {
                        m.selected.clear();
                    }
                });
                egui::ScrollArea::both()
                    .id_salt("variant_parts")
                    .max_height(260.)
                    .show(ui, |ui| {
                        egui::Grid::new("variant_parts_grid")
                            .striped(true)
                            .show(ui, |ui| {
                                for label in [
                                    "Designator",
                                    "Assembly",
                                    "Comment",
                                    "Part Choice · source / status",
                                    "Compared assembly",
                                    "Compared comment",
                                    "Compared part",
                                ] {
                                    ui.strong(label);
                                }
                                ui.end_row();
                                for (p, (fitted, comment), (other, comp_comment)) in rows {
                                    let mut selected = m.selected.contains(&p.id);
                                    let response=ui.checkbox(&mut selected,&p.designator);
                                    if response.changed() {
                                        if selected {
                                            m.selected.insert(p.id);
                                        } else {
                                            m.selected.remove(&p.id);
                                        }
                                        m.load_comment(s);
                                    }
                                    ui.label(if fitted { "Fitted" } else { "Not Fitted" });
                                    ui.label(comment);
                                    let a=alternate(current,p.physical_id());
                                    let choices=eda_engine::variants::alternatives(s,current,p);
                                    let active = m.active;
                                    let picker=|ui:&mut egui::Ui,command:&mut Option<Command>|{
                                        if let Some(variant_id)=active{
                                        let mut set=|choice|*command=Some(Command::VaryComponents{variant_id,component_ids:vec![p.id],change:VariationEdit::Alternate(choice)});
                                        for c in &choices{
                                            if ui.button(format!("Approved · {} {}",c.manufacturer,c.mpn)).clicked(){set(Some(c.clone()));ui.close();}
                                        }
                                        if choices.is_empty(){ui.label("No approved choices for this fitted design. Check ActiveBOM or repeated sheets.");}
                                        if ui.button("Clear alternate").clicked(){set(None);ui.close();}
                                        }
                                    };
                                    if response.double_clicked() {
                                        locate=Some((Tab::Schematic,p.id,p.position));
                                    }
                                    response.context_menu(|ui| {
                                        if ui.button("Cross Probe").clicked(){
                                            locate=Some((Tab::Schematic,p.id,p.position));
                                            ui.close();
                                        }
                                        if let Some(variant_id)=m.active {
                                            if ui.button("Edit Component Variation…").clicked(){
                                                m.selected=HashSet::from([p.id]);
                                                m.load_comment(s);
                                                ui.close();
                                            }
                                            for (label,change) in [("Fitted",VariationEdit::NotFitted(false)),("Not Fitted",VariationEdit::NotFitted(true)),("Reset to Base",VariationEdit::Reset)] {
                                                if ui.button(label).clicked(){
                                                    command=Some(Command::VaryComponents{variant_id,component_ids:vec![p.id],change});
                                                    ui.close();
                                                }
                                            }
                                            ui.separator();
                                            picker(ui,&mut command);
                                        }
                                    });

                                    let label=if let Some(a)=a{
                                        format!("{} · {} {}",eda_engine::variants::alternate_status(s,current,p,&a),a.manufacturer,a.mpn)
                                    }else{choices.first().map_or_else(||"Base · unassigned".into(),|a|format!("Base · {} {}",a.manufacturer,a.mpn))};
                                    ui.menu_button(label,|ui|picker(ui,&mut command));
                                    ui.label(if other { "Fitted" } else { "Not Fitted" });
                                    ui.label(comp_comment);
                                    ui.label(alternate(comparison,p.physical_id()).map_or_else(||"Base".into(),|a|format!("{} {}",a.manufacturer,a.mpn)));
                                    ui.end_row();
                                }
                            });
                    });
                if let Some(variant_id) = m.active {
                    ui.add_enabled_ui(!m.selected.is_empty(), |ui| {
                        let mut change = None;
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Not Fitted").clicked() {
                                change = Some(VariationEdit::NotFitted(true));
                            }
                            if ui.button("Fitted").clicked() {
                                change = Some(VariationEdit::NotFitted(false));
                            }
                            if ui.button("Reset to Base").clicked() {
                                change = Some(VariationEdit::Reset);
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Comment");
                            if ui
                                .add(egui::TextEdit::singleline(&mut m.comment).hint_text(
                                    if m.mixed_comments {
                                        "Mixed comments"
                                    } else {
                                        ""
                                    },
                                ))
                                .changed()
                            {
                                m.mixed_comments = false;
                            }
                            if ui
                                .add_enabled(!m.mixed_comments, egui::Button::new("Set Comment"))
                                .clicked()
                            {
                                change = Some(VariationEdit::Comment(Some(m.comment.clone())));
                            }
                            if ui.button("Inherit Comment").clicked() {
                                change = Some(VariationEdit::Comment(None));
                            }
                        });
                        if let Some(change) = change {
                            let mut component_ids: Vec<_> = m.selected.iter().copied().collect();
                            component_ids.sort_unstable();
                            command = Some(Command::VaryComponents {
                                variant_id,
                                component_ids,
                                change,
                            });
                        }
                    });
                }
                if m.selected.len() == 1
                    && let Some(source) = m.selected.iter().next()
                {
                    ui.horizontal(|ui| {
                        if let Some(p) = s.schematic.components.iter().find(|p| p.id == *source)
                            && ui.button("Locate on Schematic").clicked()
                        {
                            locate = Some((Tab::Schematic, p.id, p.position));
                        }
                        if let Some(p) = s.pcb.components.iter().find(|p| {
                            s.schematic.components.iter().any(|c| {
                                c.id == *source && c.physical_id() == p.source_component_id
                            })
                        }) && ui.button("Locate on PCB").clicked()
                        {
                            locate = Some((Tab::Pcb, p.id, p.position));
                        }
                    });
                }
            });
        self.variants.open = open;
        if !open {
            self.variants.form = None;
        }
        if let Some(command) = command {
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
                if let Some(s) = &self.state {
                    self.variants.load_comment(s);
                }
            } else {
                self.variants.message = self.status.clone();
            }
        }
        if let Some((tab, id, at)) = locate {
            let tab = if tab.is_schematic() {
                self.tab_for_object(id)
            } else {
                tab
            };
            self.select_tab(tab);
            self.selection.replace(Some(id));
            self.focused = Some((tab, at));
            self.jump_marker = self.focused;
            self.variants.open = false;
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
