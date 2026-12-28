//! Working-copy operations in the board Rules editor. Only Apply submits the policy.
use super::*;
use eda_engine::rule_sets::{self as files, Action, Options, Target, owner};
use eda_model::routing::RuleSet;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Sets {
    group: Option<Option<Id>>,
    selected: BTreeSet<usize>,
    anchor: usize,
    query: String,
    edit: bool,
    prompt: Option<Prompt>,
    note: String,
    focus: bool,
    deleted: Option<(Policy, Option<Id>)>,
}
enum Prompt {
    Name(Option<Id>, String),
    Delete(Id),
    Transfer(Box<Transfer>),
}
struct Transfer {
    import: bool,
    path: String,
    file: Option<(Vec<u8>, files::File)>,
    options: Options,
    new_name: String,
    revision: u64,
    error: String,
}
#[derive(Clone, Copy)]
enum Task {
    Add,
    Rename(Id),
    Duplicate(Id),
    Toggle(Id),
    Delete(Id),
    Move(Option<Id>),
    Width,
    Transfer(bool),
    Undo,
}

fn set_actions(ui: &mut egui::Ui, task: &mut Option<Task>, p: &Policy, id: Option<Id>) {
    if ui.button("Add Rule Set…").clicked() {
        *task = Some(Task::Add);
    }
    if let Some(g) = p.group(id) {
        if ui.button("Rename…").clicked() {
            *task = Some(Task::Rename(g.id));
        }
        if ui.button("Duplicate Rule Set").clicked() {
            *task = Some(Task::Duplicate(g.id));
        }
        if ui
            .button(if g.disabled {
                "Enable Rule Set"
            } else {
                "Disable Rule Set"
            })
            .clicked()
        {
            *task = Some(Task::Toggle(g.id));
        }
        if ui
            .add_enabled(!g.force, egui::Button::new("Delete Rule Set…"))
            .on_disabled_hover_text("Clear Force Batch Check and save first")
            .clicked()
        {
            *task = Some(Task::Delete(g.id));
        }
    }
    if ui.button("Add Width Rule").clicked() {
        *task = Some(Task::Width);
    }
    if ui.button("Export Rules…").clicked() {
        *task = Some(Task::Transfer(false));
    }
    if ui.button("Import Rules…").clicked() {
        *task = Some(Task::Transfer(true));
    }
    if task.is_some() {
        ui.close();
    }
}
fn destinations(ui: &mut egui::Ui, p: &Policy, task: &mut Option<Task>) {
    for id in std::iter::once(None).chain(p.sets.iter().map(|g| Some(g.id))) {
        if ui.button(owner(p, id)).clicked() {
            *task = Some(Task::Move(id));
            ui.close();
        }
    }
}
fn scope(s: &ProjectState, r: &Rule) -> String {
    let p = &s.pcb;
    let mut out = Vec::new();
    if let Some(n) = p.nets.iter().find(|n| Some(n.id) == r.net) {
        out.push(n.name.clone());
    }
    if let Some(c) = &r.class {
        out.push(c.clone());
    }
    if let Some(c) = p.components.iter().find(|c| Some(c.id) == r.component) {
        out.push(c.designator.clone());
    }
    if let Some(l) = r.layer {
        out.push(p.board.title(l));
    }
    if !r.exclude_nets.is_empty() {
        out.push(format!("{} excluded", r.exclude_nets.len()));
    }
    if out.is_empty() {
        "All".into()
    } else {
        out.join(" · ")
    }
}
impl Sets {
    fn select(&mut self, group: Option<Option<Id>>) {
        self.group = group;
        self.anchor = 0;
        self.selected.clear();
        self.edit = false;
    }
    fn choose(&mut self, ui: &egui::Ui, i: usize, p: &Policy) {
        let m = ui.input(|i| i.modifiers);
        if m.shift {
            self.selected = (self.anchor.min(i)..=self.anchor.max(i))
                .filter(|&j| {
                    p.rules
                        .get(j)
                        .is_some_and(|r| self.group.is_none_or(|g| g == r.set))
                })
                .collect();
        } else {
            if !m.command && !m.ctrl {
                self.selected.clear();
            }
            if !self.selected.insert(i) {
                self.selected.remove(&i);
            }
            self.anchor = i;
        }
        self.edit = self.selected.len() == 1;
    }
    fn task(&mut self, t: Task, p: &mut Policy, s: &ProjectState) -> anyhow::Result<()> {
        self.note.clear();
        match t {
            Task::Add => {
                self.focus = true;
                self.prompt = Some(Prompt::Name(None, String::new()));
            }
            Task::Rename(id) => {
                self.focus = true;
                self.prompt = Some(Prompt::Name(Some(id), owner(p, Some(id)).into()));
            }
            Task::Toggle(id) => {
                if let Some(g) = p.sets.iter_mut().find(|g| g.id == id) {
                    g.disabled = !g.disabled;
                }
            }
            Task::Duplicate(id) => self.select(Some(Some(files::duplicate(p, id)?))),
            Task::Delete(id) => self.prompt = Some(Prompt::Delete(id)),
            Task::Undo => {
                if let Some((before, id)) = self.deleted.take() {
                    *p = before;
                    self.select(Some(id));
                }
            }
            Task::Width => {
                let set = self.group.flatten();
                let name = unique("Width", p.rules.iter().map(|r| r.name.clone()));
                p.rules.insert(
                    0,
                    Rule {
                        set,
                        id: Some(Id::new_v4()),
                        name,
                        width: Some([Some(Microns::whole(150)), None, None]),
                        ..Default::default()
                    },
                );
                self.selected = BTreeSet::from([0]);
                self.anchor = 0;
                self.edit = true;
                self.focus = true;
            }
            Task::Move(target) => {
                anyhow::ensure!(
                    !self.selected.is_empty()
                        && self.selected.iter().all(|&i| p
                            .rules
                            .get(i)
                            .is_some_and(|r| p.portable(&s.pcb, r)
                                && p.group(r.set).is_none_or(|g| !g.force))),
                    "Select independent Width rules. Clear source Force Batch Check and save before moving."
                );
                for &i in &self.selected {
                    let r = &mut p.rules[i];
                    r.id.get_or_insert_with(Id::new_v4);
                    r.set = target;
                }
                self.group = Some(target);
            }
            Task::Transfer(import) => {
                let file = if import {
                    None
                } else {
                    let mut indices = self.selected.clone();
                    if indices.is_empty() {
                        indices.extend(
                            p.rules
                                .iter()
                                .enumerate()
                                .filter(|(_, r)| self.group.is_none_or(|g| g == r.set))
                                .map(|(i, _)| i),
                        );
                    }
                    let f = files::export(&s.pcb, p, &indices)?;
                    Some((serde_json::to_vec_pretty(&f)?, f))
                };
                self.prompt = Some(Prompt::Transfer(Box::new(Transfer {
                    import,
                    path: String::new(),
                    file,
                    options: Options::default(),
                    new_name: String::new(),
                    revision: s.pcb.revision,
                    error: String::new(),
                })));
            }
        }
        Ok(())
    }
    fn dialog(&mut self, ctx: &egui::Context, p: &mut Policy, s: &ProjectState) {
        let Some(mut prompt) = self.prompt.take() else {
            return;
        };
        let mut done = false;
        let modal = surface::dialog(ctx, "rule set prompt").show(ctx, |ui| {
            match &mut prompt {
                Prompt::Name(id, name) => {
                    surface::title(
                        ui,
                        if id.is_some() {
                            "Rename Rule Set"
                        } else {
                            "Add Rule Set"
                        },
                        surface::Size::Form,
                    );
                    ui.label("Rule Set Name");
                    let field = ui.text_edit_singleline(name);
                    if std::mem::take(&mut self.focus) {
                        field.request_focus();
                    }
                    let mut next = p.clone();
                    let target = id.unwrap_or_else(Id::new_v4);
                    if let Some(g) = next.sets.iter_mut().find(|g| g.id == target) {
                        g.name = name.clone();
                    } else {
                        next.sets.push(RuleSet {
                            id: target,
                            name: name.clone(),
                            disabled: false,
                            force: false,
                        });
                    }
                    let valid = next.validate(&s.pcb);
                    if let Err(e) = valid
                        && !name.is_empty()
                    {
                        ui.colored_label(Color32::ORANGE, e);
                    }
                    if ui
                        .add_enabled(
                            valid.is_ok(),
                            egui::Button::new(if id.is_some() { "Rename" } else { "Add" }),
                        )
                        .clicked()
                        || (valid.is_ok() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    {
                        *p = next;
                        self.select(Some(Some(target)));
                        done = true;
                    }
                }
                Prompt::Delete(id) => {
                    surface::title(ui, "Delete Rule Set", surface::Size::Form);
                    let names = p
                        .rules
                        .iter()
                        .filter(|r| r.set == Some(*id))
                        .map(|r| r.name.clone())
                        .collect::<Vec<_>>();
                    ui.label(format!(
                        "Remove {} and {} member rules on Apply?",
                        owner(p, Some(*id)),
                        names.len()
                    ));
                    egui::ScrollArea::vertical()
                        .max_height(160.)
                        .show(ui, |ui| {
                            for n in names {
                                ui.label(egui::RichText::new(n).strikethrough());
                            }
                        });
                    if ui.button("Delete Rule Set").clicked() {
                        self.deleted = Some((p.clone(), Some(*id)));
                        p.rules.retain(|r| r.set != Some(*id));
                        p.sets.retain(|g| g.id != *id);
                        self.select(None);
                        done = true;
                    }
                }
                Prompt::Transfer(d) => {
                    done = d.show(ui, p, s);
                    if done {
                        self.select(None);
                        self.note = if d.import {
                            "Imported into draft · Apply to update PCB"
                        } else {
                            "Exported Width rules"
                        }
                        .into();
                    }
                }
            }
            if ui.button("Cancel").clicked() {
                done = true;
            }
        });
        if !done && !modal.should_close() {
            self.prompt = Some(prompt);
        }
    }
}
impl Editor {
    pub(in crate::desktop::ui) fn set_prompt(&self) -> bool {
        self.sets.prompt.is_some()
    }
    pub(in crate::desktop::ui) fn reveal_owner(&mut self, row: usize) {
        self.sets.select(None);
        self.sets.selected.insert(row);
        self.sets.anchor = row;
        self.sets.edit = true;
    }
    pub(in crate::desktop::ui) fn reset_sets(&mut self) {
        self.sets = Sets::default();
    }
    fn sets_tree(
        &mut self,
        ui: &mut egui::Ui,
        p: &Policy,
        original: &Policy,
        height: f32,
        task: &mut Option<Task>,
    ) {
        let v = &mut self.sets;
        ui.set_width(195.);
        ui.add(
            egui::TextEdit::singleline(&mut v.query)
                .hint_text("Search")
                .desired_width(190.),
        );
        egui::ScrollArea::both()
            .id_salt("sets tree")
            .auto_shrink([false, false])
            .max_height((height - 62.).max(80.))
            .show(ui, |ui| {
                let root = ui.selectable_label(v.group.is_none(), "All Rules");
                if root.clicked() || root.secondary_clicked() {
                    v.select(None);
                }
                root.context_menu(|ui| set_actions(ui, task, p, None));
                for id in std::iter::once(None).chain(p.sets.iter().map(|g| Some(g.id))) {
                    let name = owner(p, id);
                    let active = p.group(id).is_none_or(|g| !g.disabled);
                    let q = v.query.to_lowercase();
                    let all = name.to_lowercase().contains(&q);
                    let rows = p
                        .rules
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| r.set == id && (all || r.name.to_lowercase().contains(&q)))
                        .collect::<Vec<_>>();
                    if !all && rows.is_empty() {
                        continue;
                    }
                    let mut label = egui::RichText::new(format!(
                        "{name} ({}){}",
                        rows.len(),
                        if active { "" } else { " · Disabled" }
                    ));
                    if !active {
                        label = label.weak();
                    }
                    if let Some(g) = p.group(id) {
                        if let Some(old) = original.group(id) {
                            if old != g {
                                label = egui::RichText::new(format!(
                                    "* {name} ({}){}",
                                    rows.len(),
                                    if active { "" } else { " · Disabled" }
                                ))
                                .strong();
                            }
                        } else {
                            label = label.strong();
                        }
                    }
                    let set = ui.selectable_label(
                        v.group == Some(id) && v.selected.is_empty(),
                        (
                            surface::gutter(if id.is_none() {
                                "Default Rule Set"
                            } else {
                                "Rule Set"
                            }),
                            label,
                        ),
                    );
                    if set.clicked() || set.secondary_clicked() {
                        v.select(Some(id));
                    }
                    set.context_menu(|ui| set_actions(ui, task, p, id));
                    ui.indent(("set", id), |ui| {
                        let width = ui.selectable_label(false, "Routing › Width");
                        if width.clicked() || width.secondary_clicked() {
                            v.select(Some(id));
                        }
                        width.context_menu(|ui| set_actions(ui, task, p, id));
                        for (i, r) in rows {
                            let mut name =
                                egui::RichText::new(format!("    #{} {}", i + 1, r.name));
                            if r.disabled || !active {
                                name = name.weak();
                            }
                            let row = ui.selectable_label(v.selected.contains(&i), name);
                            if row.clicked() || row.secondary_clicked() && !v.selected.contains(&i)
                            {
                                if v.group != Some(id) {
                                    v.select(Some(id));
                                }
                                v.choose(ui, i, p);
                                self.row = i;
                            }
                            row.context_menu(|ui| {
                                ui.menu_button("Move to", |ui| destinations(ui, p, task));
                            });
                        }
                    });
                }
                if let Some((old, id)) = &v.deleted {
                    let text = egui::RichText::new(owner(old, *id)).strikethrough();
                    ui.label(text).context_menu(|ui| {
                        if ui.button("Undo Deletion").clicked() {
                            *task = Some(Task::Undo);
                            ui.close();
                        }
                    });
                }
            });
        if ui.button("+ Add Rule Set…").clicked() {
            *task = Some(Task::Add);
        }
    }
    pub(super) fn sets_editor(&mut self, ui: &mut egui::Ui, p: &mut Policy, s: &ProjectState) {
        let height = (ui.ctx().content_rect().height() - 278.).clamp(210., 480.);
        let mut task = None;

        if self
            .sets
            .group
            .flatten()
            .is_some_and(|id| p.group(Some(id)).is_none())
        {
            self.sets.select(None);
        }
        self.sets.selected.retain(|&i| {
            p.rules
                .get(i)
                .is_some_and(|r| self.sets.group.is_none_or(|g| r.set == g))
        });
        if let Some((old, id)) = &self.sets.deleted {
            let mut deleted = old.clone();
            deleted.rules.retain(|r| r.set != *id);
            deleted.sets.retain(|g| Some(g.id) != *id);
            if *p != deleted {
                self.sets.deleted = None;
            }
        }
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| self.sets_tree(ui, p, &s.pcb.board.routing, height, &mut task));
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width((ui.ctx().content_rect().width() - 310.).clamp(385., 610.));
                let v = &mut self.sets;
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Add Width Rule").clicked() {
                        task = Some(Task::Width);
                    }
                    ui.add_enabled_ui(!v.selected.is_empty(), |ui| {
                        ui.menu_button("Move to", |ui| destinations(ui, p, &mut task));
                    });
                    ui.menu_button("Rule Set", |ui| {
                        set_actions(ui, &mut task, p, v.group.flatten())
                    });
                    if ui.button("Import…").clicked() {
                        task = Some(Task::Transfer(true));
                    }
                    if ui.button("Export…").clicked() {
                        task = Some(Task::Transfer(false));
                    }
                    if ui.button("Priorities").clicked() {
                        v.group = None;
                        v.edit = false;
                    }
                });
                if !v.note.is_empty() {
                    ui.colored_label(Color32::ORANGE, &v.note);
                }
                if v.deleted.is_some() && ui.button("Undo Deletion").clicked() {
                    task = Some(Task::Undo);
                }
                let h = if v.edit {
                    (height * 0.29).max(65.)
                } else {
                    height - 48.
                };
                egui::ScrollArea::both()
                    .id_salt("rule summary")
                    .max_height(h)
                    .min_scrolled_height(50.)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Grid::new("ordered width")
                            .striped(true)
                            .show(ui, |ui| {
                                for l in
                                    ["Priority", "Enabled", "Name", "Rule Set", "Scope", "Width"]
                                {
                                    ui.strong(l);
                                }
                                ui.end_row();
                                for i in 0..p.rules.len() {
                                    let r = &p.rules[i];
                                    if v.group.is_some_and(|id| id != r.set) {
                                        continue;
                                    }
                                    let selected = v.selected.contains(&i);
                                    let mut yes = !r.disabled;
                                    let mut row =
                                        ui.selectable_label(selected, format!("#{}", i + 1));
                                    let changed = ui.checkbox(&mut yes, "").changed();
                                    row = row.union(ui.selectable_label(selected, &r.name));
                                    let off = p.group(r.set).is_some_and(|g| g.disabled);
                                    ui.label(format!(
                                        "{}{}",
                                        owner(p, r.set),
                                        if off { " · Disabled" } else { "" }
                                    ));
                                    ui.label(scope(s, r));
                                    ui.label(r.width.map_or("—".into(), |w| {
                                        w.map(|v| v.map_or("—".into(), |n| display(n, self.mm)))
                                            .join(" / ")
                                    }));
                                    if row.clicked() || row.secondary_clicked() && !selected {
                                        v.choose(ui, i, p);
                                        self.row = i;
                                    }
                                    if row.double_clicked() {
                                        v.edit = true;
                                        v.selected = BTreeSet::from([i]);
                                        self.row = i;
                                    }
                                    row.context_menu(|ui| {
                                        ui.menu_button("Move to", |ui| {
                                            destinations(ui, p, &mut task)
                                        });
                                    });
                                    if changed {
                                        p.rules[i].disabled = !yes;
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                if let Some(&i) = v.selected.first().filter(|_| v.selected.len() == 1) {
                    self.row = i;
                    ui.horizontal_wrapped(|ui| {
                        for (label, j) in [
                            ("Increase Priority", i.saturating_sub(1)),
                            ("Decrease Priority", i + 1),
                        ] {
                            if ui
                                .add_enabled(i != j && j < p.rules.len(), egui::Button::new(label))
                                .clicked()
                            {
                                p.rules.swap(i, j);
                                v.anchor = j;
                                v.selected = BTreeSet::from([j]);
                                self.row = j;
                            }
                        }
                        let can = p.portable(&s.pcb, &p.rules[self.row])
                            && p.group(p.rules[self.row].set).is_none_or(|g| !g.force);
                        if ui
                            .add_enabled(can, egui::Button::new("Delete Rule"))
                            .clicked()
                        {
                            p.rules.remove(self.row);
                            v.selected.clear();
                            v.edit = false;
                        }
                        if ui.button("Edit Rule").clicked() {
                            v.edit = true;
                        }
                    });
                    if v.edit && !v.selected.is_empty() {
                        let i = self.row;
                        egui::ScrollArea::both()
                            .id_salt("width edit")
                            .max_height((height - h - 85.).max(82.))
                            .min_scrolled_height(68.)
                            .show(ui, |ui| {
                                if !p.portable(&s.pcb, &p.rules[i]) {
                                    ui.label(
                                        "Protected or mixed rule · retain in Default Rule Set.",
                                    );
                                    if ui.button("Open Physical Rule").clicked() {
                                        self.tab = 9;
                                    }
                                    return;
                                }
                                let r = &mut p.rules[i];
                                ui.horizontal(|ui| {
                                    ui.label("Name");
                                    let name = ui.text_edit_singleline(&mut r.name);
                                    if std::mem::take(&mut v.focus) {
                                        name.request_focus();
                                    }
                                    ui.label(format!("Priority #{}", i + 1));
                                });
                                ui.horizontal(|ui| {
                                    for ((label, cell), start) in
                                        ["Minimum", "Preferred", "Maximum"]
                                            .into_iter()
                                            .zip(r.width.as_mut().unwrap())
                                            .zip([150, 250, 500])
                                    {
                                        ui.vertical(|ui| {
                                            let mut on = cell.is_some();
                                            if ui.checkbox(&mut on, label).changed() {
                                                *cell = on.then_some(Microns::whole(start));
                                            }
                                            if let Some(n) = cell {
                                                field(ui, n, self.mm, false);
                                            }
                                        });
                                    }
                                });
                                ui.horizontal_wrapped(|ui| {
                                    pick(
                                        ui,
                                        "Net",
                                        &mut r.net,
                                        s.pcb.nets.iter().map(|n| (n.id, n.name.clone())),
                                    );
                                    pick(
                                        ui,
                                        "Layer",
                                        &mut r.layer,
                                        s.pcb
                                            .board
                                            .layers()
                                            .into_iter()
                                            .filter(|&l| s.pcb.board.signal(l))
                                            .map(|l| (l, s.pcb.board.title(l))),
                                    );
                                    pick(
                                        ui,
                                        "Class",
                                        &mut r.class,
                                        p.classes.iter().map(|c| (c.name.clone(), c.name.clone())),
                                    );
                                    pick(
                                        ui,
                                        "Component",
                                        &mut r.component,
                                        s.pcb
                                            .components
                                            .iter()
                                            .map(|c| (c.id, c.designator.clone())),
                                    );
                                });
                                ui.collapsing(
                                    format!("Excluded nets ({})", r.exclude_nets.len()),
                                    |ui| {
                                        for n in &s.pcb.nets {
                                            let mut yes = r.exclude_nets.contains(&n.id);
                                            if ui.checkbox(&mut yes, &n.name).changed() {
                                                if yes {
                                                    r.exclude_nets.push(n.id);
                                                } else {
                                                    r.exclude_nets.retain(|&id| id != n.id);
                                                }
                                            }
                                        }
                                    },
                                );
                            });
                    }
                }
            });
        });
        if let Some(t) = task
            && let Err(e) = self.sets.task(t, p, s)
        {
            self.sets.note = e.to_string();
        }
        self.sets.dialog(ui.ctx(), p, s);
    }
}
impl Transfer {
    fn show(&mut self, ui: &mut egui::Ui, p: &mut Policy, s: &ProjectState) -> bool {
        let bounds = surface::title(
            ui,
            if self.import {
                "Import Rules"
            } else {
                "Export Rules"
            },
            surface::Size::Review,
        );
        ui.small("Copperfold Width rules 1 · .cfwidth · Altium .rul files are unsupported");
        ui.horizontal(|ui| {
            if ui.text_edit_singleline(&mut self.path).changed() && self.import {
                self.file = None;
            }
            if ui.button("Browse…").clicked() {
                let chooser =
                    rfd::FileDialog::new().add_filter("Copperfold Width rules", &["cfwidth"]);
                if let Some(path) = if self.import {
                    chooser.pick_file()
                } else {
                    chooser.set_file_name("Width.cfwidth").save_file()
                } {
                    self.path = path.display().to_string();
                    if self.import {
                        self.file = None;
                    }
                }
            }
            if self.import && ui.button("Preview").clicked() {
                self.file = None;
                let result = (|| -> anyhow::Result<_> {
                    anyhow::ensure!(
                        std::fs::metadata(&self.path)?.len() <= 8 * 1024 * 1024,
                        "File too large"
                    );
                    let bytes = std::fs::read(&self.path)?;
                    let file = serde_json::from_slice(&bytes)?;
                    Ok((bytes, file))
                })();
                match result {
                    Ok(f) => {
                        self.file = Some(f);
                        self.options = Default::default();
                        self.error.clear();
                    }
                    Err(e) => self.error = e.to_string(),
                }
            }
        });
        let mut done = false;
        if let Some((bytes, file)) = &self.file {
            let mut candidate = None;
            egui::ScrollArea::both()
                .max_height((bounds.y - 220.).max(95.))
                .show(ui, |ui| {
                    if self.import {
                        let opts = &mut self.options;
                        let title = match &opts.target {
                            Target::All => "All Rules",
                            Target::Existing(id) => owner(p, *id),
                            Target::New(_) => "New Rule Set",
                        };
                        egui::ComboBox::from_label("Import into")
                            .selected_text(title)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut opts.target, Target::All, "All Rules");
                                ui.selectable_value(
                                    &mut opts.target,
                                    Target::New(self.new_name.clone()),
                                    "New Rule Set",
                                );
                                for id in
                                    std::iter::once(None).chain(p.sets.iter().map(|g| Some(g.id)))
                                {
                                    ui.selectable_value(
                                        &mut opts.target,
                                        Target::Existing(id),
                                        owner(p, id),
                                    );
                                }
                            });
                        if let Target::New(name) = &mut opts.target {
                            ui.text_edit_singleline(name);
                            self.new_name = name.clone();
                        }
                    }
                    for g in &file.sets {
                        ui.strong(format!(
                            "{} · {}",
                            g.name,
                            if g.disabled { "Disabled" } else { "Enabled" }
                        ));
                        if self.import {
                            let action = self.options.actions.entry(g.name.clone()).or_default();
                            ui.radio_value(
                                action,
                                Action::Add,
                                "Add to existing rules · suffix duplicates",
                            );
                            ui.radio_value(
                                action,
                                Action::Matching,
                                "Add and replace matching rules",
                            );
                            ui.radio_value(action, Action::Replace, "Replace all");
                        }
                    }
                    ui.separator();
                    for (i, w) in file.widths.iter().enumerate() {
                        if self.import {
                            let mut yes = !self.options.omit.contains(&i);
                            if ui.checkbox(&mut yes, w.summary()).changed() {
                                if yes {
                                    self.options.omit.remove(&i);
                                } else {
                                    self.options.omit.insert(i);
                                }
                            }
                        } else {
                            ui.label(w.summary());
                        }
                    }
                    if self.import {
                        match files::preview(s, p, file, &self.options) {
                            Ok((next, log)) => {
                                for l in log {
                                    ui.label(l);
                                }
                                candidate = Some(next);
                            }
                            Err(e) => {
                                ui.colored_label(Color32::ORANGE, e.to_string());
                            }
                        }
                    } else {
                        ui.label(format!(
                            "{} omitted · Force settings stay local",
                            p.rules.len() - file.widths.len()
                        ));
                    }
                });
            if s.pcb.revision != self.revision {
                ui.colored_label(Color32::ORANGE, "PCB changed · cancel and refresh rules");
            } else if self.import {
                if ui
                    .add_enabled(
                        candidate.is_some(),
                        egui::Button::new("Confirm Import into Draft"),
                    )
                    .clicked()
                {
                    if std::fs::read(&self.path).is_ok_and(|current| current == *bytes) {
                        *p = candidate.unwrap();
                        done = true;
                    } else {
                        self.error = "File changed · preview again".into();
                    }
                }
            } else if ui.button("Export to New File").clicked() {
                let save = (|| -> anyhow::Result<()> {
                    use std::io::Write;
                    let path = std::path::absolute(&self.path)?;
                    let mut f = tempfile::NamedTempFile::new_in(
                        path.parent()
                            .ok_or_else(|| anyhow::anyhow!("Choose a file"))?,
                    )?;
                    f.write_all(bytes)?;
                    f.as_file().sync_all()?;
                    f.persist_noclobber(path)?;
                    Ok(())
                })();
                match save {
                    Ok(()) => done = true,
                    Err(e) => self.error = e.to_string(),
                }
            }
        }
        if !self.error.is_empty() {
            ui.colored_label(Color32::ORANGE, &self.error);
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_change_discards_index_before_priority_changes() {
        let mut s = eda_engine::fixture::power_io();
        s.manifest.set_workflow(false);
        let mut p = s.pcb.board.routing.clone();
        let group = Id::new_v4();
        p.sets.push(RuleSet {
            id: group,
            name: "Manufacturer".into(),
            disabled: false,
            force: false,
        });
        p.rules.push(Rule {
            id: Some(Id::new_v4()),
            set: Some(group),
            name: "Width".into(),
            width: Some([Some(Microns::whole(250)), None, None]),
            ..Default::default()
        });
        let mut ed = Editor::default();
        ed.sets.select(Some(Some(group)));
        ed.sets.selected.insert(p.rules.len() - 1);
        ed.sets.edit = true;
        let ctx = egui::Context::default();
        for tab in [9, 0] {
            ed.tab = tab;
            let mut output = ctx.run_ui(Default::default(), |ui| {
                ed.document(ui, s.clone(), &mut p, true);
            });
            output.textures_delta.clear();
            if tab == 9 {
                p.rules.insert(
                    0,
                    Rule {
                        name: "Local".into(),
                        clearance: Some(Microns::whole(200)),
                        ..Default::default()
                    },
                );
            }
            assert!(ed.sets.selected.is_empty());
            assert!(!ed.sets.edit);
        }
    }
}
