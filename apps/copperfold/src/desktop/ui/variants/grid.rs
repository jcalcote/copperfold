use super::*;
use std::collections::{BTreeMap, BTreeSet};
type Locate = Option<(Id, bool)>;
fn group_command(edit: GroupEdit) -> Command {
    Command::EditVariantGroup {
        edit: Box::new(edit),
    }
}
fn subscribers(s: &ProjectState, g: &VariantGroup, option: Id) -> String {
    let names = g
        .subscribers
        .iter()
        .filter_map(|(v, o)| (*o == option).then_some(name(s, Some(*v))))
        .collect::<Vec<_>>();
    if names.is_empty() {
        "No subscribers".into()
    } else {
        format!("Used by {}", names.join(", "))
    }
}
fn names(rows: &[Row], ids: &HashSet<Id>) -> String {
    rows.iter()
        .filter(|r| ids.contains(&r.id))
        .map(|r| r.designator.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}
fn label(r: &Row, p: Option<&PartVariation>) -> String {
    let fitted = p.is_none_or(|p| !p.not_fitted)
        && (!r.component.part_options.dnp || p.is_some_and(|p| p.refit));
    if !fitted {
        return "Not Fitted".into();
    }
    if let Some(a) = p.and_then(|p| p.alternate.as_ref()) {
        return a.mpn.clone();
    }
    "Fitted".into()
}
fn field<'a>(r: &'a Row, p: Option<&'a PartVariation>, key: &str) -> Option<&'a str> {
    if key == "Comment" {
        return Some(
            p.and_then(|p| p.comment.as_deref())
                .unwrap_or(&r.component.value),
        );
    }
    p.and_then(|p| p.parameters.get(key))
        .or_else(|| r.parameters.get(key))
        .map(String::as_str)
}
fn mixed<'a>(mut values: impl Iterator<Item = Option<&'a str>>) -> String {
    let first = values.next().flatten();
    if values.any(|v| v != first) {
        "<mixed>".into()
    } else {
        match first {
            None => "—",
            Some("") => "<blank>",
            Some(v) => v,
        }
        .into()
    }
}
type Overrides = BTreeMap<Id, PartVariation>;
fn has_field(p: &PartVariation, key: &str) -> bool {
    match key {
        "Comment" => p.comment.is_some(),
        "Fitted" => p.not_fitted || p.refit,
        "Alternate Part" => p.alternate.is_some(),
        _ => p.parameters.contains_key(key),
    }
}
fn inherited_fields(
    groups: &BTreeMap<Id, VariantGroup>,
    active: Option<Id>,
    selected: &[&Row],
) -> BTreeMap<String, BTreeSet<String>> {
    let mut fields = BTreeMap::<String, BTreeSet<String>>::new();
    let Some(active) = active else { return fields };
    for g in groups.values() {
        let Some(option) = g.subscribers.get(&active).and_then(|id| g.options.get(id)) else {
            continue;
        };
        for row in selected {
            let Some(p) = option.parts.get(&row.id) else {
                continue;
            };
            for key in ["Fitted", "Alternate Part", "Comment"]
                .into_iter()
                .chain(p.parameters.keys().map(String::as_str))
            {
                if has_field(p, key) {
                    let prefix = if selected.len() > 1 {
                        format!("{} · ", row.designator)
                    } else {
                        String::new()
                    };
                    fields
                        .entry(key.into())
                        .or_default()
                        .insert(format!("{prefix}{} / {}", g.name, option.name));
                }
            }
        }
    }
    fields
}
fn variation_menu(
    ui: &mut egui::Ui,
    selected: &HashSet<Id>,
    direct: &Overrides,
    choice: &mut Option<VariationEdit>,
    alternate: &mut bool,
) {
    for (text, edit) in [
        ("Fitted", VariationEdit::NotFitted(false)),
        ("Not Fitted", VariationEdit::NotFitted(true)),
        ("Inherit Fit", VariationEdit::InheritFit),
    ] {
        let enabled = edit != VariationEdit::InheritFit
            || selected
                .iter()
                .any(|id| direct.get(id).is_some_and(|p| has_field(p, "Fitted")));
        if ui.add_enabled(enabled, egui::Button::new(text)).clicked() {
            *choice = Some(edit);
            ui.close()
        }
    }
    if ui
        .add_enabled(selected.len() == 1, egui::Button::new("Alternate Part…"))
        .clicked()
    {
        *alternate = true;
        ui.close()
    }
    if ui
        .add_enabled(
            selected.iter().any(|id| direct.contains_key(id)),
            egui::Button::new("Reset to Base"),
        )
        .clicked()
    {
        *choice = Some(VariationEdit::Reset);
        ui.close()
    }
}
fn group_name(edit: &mut GroupEdit) -> &mut String {
    match edit {
        GroupEdit::Add { name, .. }
        | GroupEdit::Rename { name, .. }
        | GroupEdit::AddOption { name, .. } => name,
        _ => unreachable!(),
    }
}
impl Manager {
    pub(super) fn confirm(&mut self, ui: &mut egui::Ui, command: &mut Option<Command>) -> bool {
        if let Some((edit, description)) = &mut self.naming {
            ui.strong(description.as_str());
            let mut save = false;
            let mut cancel = false;
            ui.horizontal_wrapped(|ui| {
                ui.label("Name");
                let draft = group_name(edit);
                ui.text_edit_singleline(draft);
                save = ui
                    .add_enabled(!draft.trim().is_empty(), egui::Button::new("Save"))
                    .clicked();
                cancel = ui.button("Cancel").clicked();
            });
            if save {
                *command = Some(group_command(edit.clone()))
            }
            if cancel {
                self.naming = None;
                self.message.clear()
            }
            return true;
        }
        if let Some((_, text)) = &self.pending {
            ui.strong("Review changes");
            ui.label(text);
            if ui.button("Apply").clicked() {
                *command = self.pending.take().map(|p| p.0)
            }
            if ui.button("Cancel").clicked() {
                self.pending = None;
            }
            return true;
        }
        false
    }
    fn option_action(
        &mut self,
        group: Id,
        g: &VariantGroup,
        option: Option<Id>,
        action: usize,
        cmd: &mut Option<Command>,
    ) {
        let label = option
            .and_then(|o| g.options.get(&o))
            .map_or(&g.name, |o| &o.name);
        match action {
            0 => {
                self.naming = Some((
                    GroupEdit::Rename {
                        group,
                        option,
                        name: label.clone(),
                    },
                    format!("Rename {label}"),
                ))
            }
            1 => {
                *cmd = Some(group_command(GroupEdit::AddOption {
                    group,
                    name: format!("{label} Copy"),
                    copy_from: option,
                }))
            }
            _ => {
                self.pending = Some((
                    group_command(GroupEdit::Remove { group, option }),
                    format!("Delete {label}? Detach subscribers first."),
                ))
            }
        }
    }
    pub(super) fn groups(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        rows: &[Row],
        cmd: &mut Option<Command>,
        locate: &mut Locate,
    ) {
        let groups = &s.manifest.variant_groups;
        if self.group.is_none() {
            self.group = groups.keys().next().copied()
        }
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("Add Group", |ui| {
                let sources = population::sources(s);
                for (idx, title) in ["Schematic Documents", "Sheet Symbols", "Component Classes"]
                    .iter()
                    .enumerate()
                {
                    ui.menu_button(*title, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(250.)
                            .show(ui, |ui| {
                                for (source, title) in sources.iter().filter(|(src, _)| match src {
                                    GroupSource::Document(_) => idx == 0,
                                    GroupSource::SheetSymbol(_) => idx == 1,
                                    GroupSource::Class(_) => idx == 2,
                                }) {
                                    if ui.button(title).clicked() {
                                        let members = population::members(s, source);
                                        let text = names(rows, &members.keys().copied().collect());
                                        self.naming = Some((
                                            GroupEdit::Add {
                                                source: source.clone(),
                                                name: title.trim_start_matches('/').into(),
                                            },
                                            format!(
                                                "Add Group · {title} · {} components · {text}",
                                                members.len()
                                            ),
                                        ));
                                        ui.close();
                                    }
                                }
                            });
                    });
                }
            });
            if ui
                .add_enabled(self.group.is_some(), egui::Button::new("Add Option"))
                .clicked()
                && let Some(group) = self.group
            {
                self.naming = Some((
                    GroupEdit::AddOption {
                        group,
                        name: "New Option".into(),
                        copy_from: None,
                    },
                    "Add Option".into(),
                ));
            }
        });
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(155.);
                for (&id, g) in groups {
                    if ui
                        .selectable_value(&mut self.group, Some(id), &g.name)
                        .changed()
                    {
                        self.selected.clear();
                        self.option = None;
                        self.clear_drafts();
                    }
                }
                ui.separator();
                if let Some(group) = self.group
                    && let Some(g) = groups.get(&group)
                {
                    ui.horizontal(|ui| {
                        for (title, index) in [("Rename", 0), ("Delete", 2)] {
                            if ui.button(title).clicked() {
                                self.option_action(group, g, None, index, cmd)
                            }
                        }
                    });
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                let Some(group) = self.group else {
                    ui.weak("Add a group to define shared component options.");
                    return;
                };
                let g = &groups[&group];
                if let Some(error) = population::drift(s, g) {
                    ui.colored_label(Color32::LIGHT_RED, error);
                    return;
                }
                if self.option.is_none_or(|id| !g.options.contains_key(&id)) {
                    self.option = g.options.keys().next().copied()
                }
                if let Some(opt) = self.option {
                    ui.horizontal_wrapped(|ui| {
                        for (&id, o) in &g.options {
                            let response = ui.selectable_value(&mut self.option, Some(id), &o.name);
                            if response.changed() {
                                self.value.clear();
                                self.parameter.clear()
                            }
                            if response.secondary_clicked() {
                                self.option = Some(id)
                            }
                            response.context_menu(|ui| {
                                for (i, text) in [
                                    "Rename      F2",
                                    "Make a copy      Ctrl+D",
                                    "Delete      Del",
                                ]
                                .iter()
                                .enumerate()
                                {
                                    if ui.button(*text).clicked() {
                                        self.option_action(group, g, Some(id), i, cmd);
                                        ui.close()
                                    }
                                }
                            });
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(subscribers(s, g, self.option.unwrap()));
                        for (i, (title, key)) in [
                            ("Rename", egui::Key::F2),
                            ("Make a copy", egui::Key::D),
                            ("Delete", egui::Key::Delete),
                        ]
                        .iter()
                        .enumerate()
                        {
                            if ui.button(*title).clicked()
                                || (!ui.ctx().egui_wants_keyboard_input()
                                    && free::exact_key(ui, *key, |m| {
                                        if i == 1 {
                                            m.ctrl && !m.shift && !m.alt
                                        } else {
                                            m.is_none()
                                        }
                                    }))
                            {
                                self.option_action(group, g, Some(opt), i, cmd);
                            }
                        }
                    });
                } else {
                    ui.weak("Add Option to edit member cells.");
                }
                self.grid(ui, s, rows, cmd, locate);
            });
        });
    }

    fn change(
        &mut self,
        s: &ProjectState,
        rows: &[Row],
        targets: HashSet<Id>,
        edit: VariationEdit,
        cmd: &mut Option<Command>,
    ) {
        let ids = targets.iter().copied().collect::<Vec<_>>();
        let describe = |name: &str, value: &Option<String>| match value {
            Some(v) if v.is_empty() => format!("Set {name} to blank"),
            Some(v) => format!("Set {name} to “{v}”"),
            None => format!("Restore inherited {name}"),
        };
        let detail = match &edit {
            VariationEdit::Parameter { name, value } => describe(name, value),
            VariationEdit::Comment(value) => describe("Comment", value),
            VariationEdit::NotFitted(true) => "Not Fitted".into(),
            VariationEdit::NotFitted(false) => "Fitted".into(),
            VariationEdit::InheritFit => "Restore inherited fit".into(),
            VariationEdit::Toggle => "Toggle Fitted/Not Fitted".into(),
            VariationEdit::Reset => "Reset to Base".into(),
            VariationEdit::Alternate(Some(a)) => format!("Choose {} {}", a.manufacturer, a.mpn),
            VariationEdit::Alternate(None) => "Clear alternate".into(),
        };
        let review = format!("{detail} · {}", names(rows, &targets));
        if self.group_mode {
            if let (Some(group), Some(option)) = (self.group, self.option) {
                let g = &s.manifest.variant_groups[&group];
                let action = group_command(GroupEdit::Vary {
                    group,
                    option,
                    parts: ids,
                    change: edit,
                });
                if targets.len() > 1 || g.subscribers.values().any(|o| *o == option) {
                    self.pending = Some((
                        action,
                        format!(
                            "{} · {} · {review}",
                            g.options[&option].name,
                            subscribers(s, g, option)
                        ),
                    ))
                } else {
                    *cmd = Some(action)
                }
            }
        } else if let Some(variant_id) = self.active {
            let action = Command::VaryComponents {
                variant_id,
                component_ids: ids,
                change: edit,
            };
            if targets.len() > 1 {
                self.pending = Some((action, format!("{} · {review}", name(s, self.active))))
            } else {
                *cmd = Some(action)
            }
        }
    }
    fn select(&mut self, ui: &egui::Ui, id: Id, visible: &[Id]) {
        let m = ui.input(|i| i.modifiers);
        if m.shift
            && let Some(anchor) = self
                .anchor
                .and_then(|a| visible.iter().position(|v| *v == a))
            && let Some(index) = visible.iter().position(|v| *v == id)
        {
            if !m.ctrl {
                self.selected.clear()
            }
            self.selected
                .extend(&visible[anchor.min(index)..=anchor.max(index)]);
        } else {
            if !m.ctrl && !m.command {
                self.selected.clear()
            }
            if !self.selected.insert(id) {
                self.selected.remove(&id);
            }
            self.anchor = Some(id);
        }
        self.parameter.clear();
        self.value.clear();
    }
    pub(super) fn grid(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        rows: &[Row],
        cmd: &mut Option<Command>,
        locate: &mut Locate,
    ) {
        let groups = &s.manifest.variant_groups;
        let group = self
            .group
            .filter(|_| self.group_mode)
            .and_then(|id| groups.get(&id));
        let option = group.and_then(|g| g.options.get(&self.option?));
        let active = self.active.and_then(|id| s.manifest.variants.get(&id));
        let other = self.comparison.and_then(|id| s.manifest.variants.get(&id));
        let empty = BTreeMap::new();
        let parts = if self.group_mode {
            option.map(|o| &o.parts)
        } else {
            active.map(|v| &v.parts)
        };
        let enabled = parts.is_some();
        let parts = parts.unwrap_or(&empty);
        // Only direct edits are resettable in Variants. Group edits must be
        // changed at their source, or detached by the subscribing variant.
        let mut unprojected;
        let direct = if !self.group_mode
            && !groups.is_empty()
            && let Some(id) = self.active
        {
            unprojected = s.manifest.clone();
            if let Err(msg) = unprojected.project_options(true) {
                ui.label(msg);
                return;
            }
            unprojected.variants.get(&id).map_or(&empty, |v| &v.parts)
        } else {
            parts
        };
        let compared = other
            .filter(|_| !self.group_mode)
            .map_or(&empty, |v| &v.parts);
        let heading = if self.group_mode {
            option.map_or("Option", |o| &o.name)
        } else {
            name(s, self.active)
        };
        let query = self.filter.trim().to_lowercase();
        if let Some(scope) = &self.editor_scope {
            let text = names(rows, scope);
            if ui
                .button(format!("Selection · {text}   |   Show all components"))
                .clicked()
            {
                self.editor_scope = None;
            }
        }
        if !self.group_mode {
            for (id, p) in direct {
                if !rows.iter().any(|r| {
                    r.id == *id && p.binding.as_ref().is_none_or(|b| b.path == r.binding.path)
                }) && ui
                    .button(format!(
                        "Missing source {} · Reset to Base",
                        p.binding
                            .as_ref()
                            .map_or_else(|| id.to_string(), |b| b.label.clone())
                    ))
                    .clicked()
                {
                    self.change(s, rows, [*id].into(), VariationEdit::Reset, cmd)
                }
            }
        }
        let mut visible = vec![];
        let mut owners = std::collections::HashMap::new();
        if !self.group_mode {
            for (&gid, g) in groups {
                for id in g.members.keys() {
                    owners.entry(*id).or_insert(gid);
                }
            }
        }
        for r in rows {
            if group.is_some_and(|g| !g.members.contains_key(&r.id))
                || self
                    .editor_scope
                    .as_ref()
                    .is_some_and(|scope| !scope.contains(&r.id))
                || self.differences && parts.get(&r.id) == compared.get(&r.id)
            {
                continue;
            }
            let c = &r.component;
            if !query.is_empty()
                && ![&r.path, &r.designator, &c.value]
                    .iter()
                    .any(|v| v.to_lowercase().contains(&query))
                && ![parts, compared].iter().any(|values| {
                    values.get(&r.id).is_some_and(|p| {
                        p.comment
                            .as_ref()
                            .is_some_and(|v| v.to_lowercase().contains(&query))
                    })
                })
            {
                continue;
            }
            if owners
                .get(&r.id)
                .is_none_or(|id| !self.collapsed.contains(id))
            {
                visible.push(r.id)
            }
        }
        visible.sort_by_key(|id| (!owners.contains_key(id), owners.get(id).copied()));
        let shown: HashSet<_> = visible.iter().copied().collect();
        let before = self.selected.len();
        self.selected.retain(|id| shown.contains(id));
        if before != self.selected.len() {
            self.clear_drafts();
        }
        self.choosing = self.choosing.filter(|id| shown.contains(id));
        ui.horizontal_wrapped(|ui|{
            if ui.button("Select All").clicked() || (!ui.ctx().egui_wants_keyboard_input() && free::exact_key(ui,egui::Key::A,|m|m.ctrl&&!m.alt&&!m.shift)){self.selected=shown;}
            if ui.button("Clear selection").clicked(){self.selected.clear()}
            if ui.button("Copy Comparison").clicked(){
                use std::fmt::Write;
                let mut text=String::from("Designator\tAssembly\tComment\tCompared assembly\tCompared comment\tParameters\tCompared parameters\n");
                let clean=|v:&str|v.replace(['\t','\r','\n']," ");
                for r in rows.iter().filter(|r|visible.contains(&r.id)){
                    let p=parts.get(&r.id);
                    let q=compared.get(&r.id);
                    let metadata=|p:Option<&PartVariation>|{
                        let mut map=r.parameters.clone();
                        if let Some(p)=p{map.extend(p.parameters.clone());}
                        serde_json::to_string(&map).unwrap()
                    };
                    writeln!(text,"{}\t{}\t{}\t{}\t{}\t{}\t{}",clean(&r.designator),clean(&label(r,p)),clean(field(r,p,"Comment").unwrap_or_default()),clean(&label(r,q)),clean(field(r,q,"Comment").unwrap_or_default()),metadata(p),metadata(q)).unwrap();
                }
                ui.ctx().copy_text(text);
            }
            ui.label(format!("{} selected / {} shown",self.selected.len(),visible.len()));
        });
        let mut change = None;
        let mut alternate = false;

        let mut all = None;
        egui::ScrollArea::both()
            .id_salt("population grid")
            .max_height(265.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Grid::new("population rows")
                    .spacing(egui::vec2(8., 1.))
                    .striped(true)
                    .show(ui, |ui| {
                        ui.add_sized(
                            [175., 19.],
                            egui::Label::new(egui::RichText::new("Component / Group").strong()),
                        );
                        ui.strong("Designator");
                        ui.strong("Base");
                        let title = ui.colored_label(
                            ui.visuals().selection.stroke.color,
                            format!("      {heading}"),
                        );
                        let pcb = title.rect.left_center() + egui::vec2(9., 0.);
                        ui.painter().rect_filled(
                            Rect::from_center_size(pcb, egui::vec2(13., 10.)),
                            1.,
                            Color32::from_rgb(44, 154, 102),
                        );
                        for x in [-3., 0., 3.] {
                            ui.painter().circle_filled(
                                pcb + egui::vec2(x, 3.),
                                1.,
                                Color32::LIGHT_GRAY,
                            );
                        }
                        if !self.group_mode {
                            ui.strong(format!("Compare · {}", name(s, self.comparison)));
                        }
                        ui.strong("Source path");
                        ui.end_row();
                        let variants_mode = !self.group_mode;
                        for folder in groups
                            .keys()
                            .copied()
                            .filter(|_| variants_mode)
                            .map(Some)
                            .chain([None])
                        {
                            if let Some(gid) = folder {
                                let g = &groups[&gid];
                                let closed = self.collapsed.contains(&gid);
                                let folder_row = ui.selectable_label(
                                    false,
                                    format!("{}       {}", if closed { "+" } else { "−" }, g.name),
                                );
                                let icon = folder_row.rect.left_center() + egui::vec2(23., 0.);
                                let gold = Color32::from_rgb(239, 203, 131);
                                ui.painter().rect_filled(
                                    Rect::from_center_size(icon, egui::vec2(13., 9.)),
                                    1.,
                                    gold,
                                );
                                ui.painter().rect_filled(
                                    Rect::from_center_size(
                                        icon + egui::vec2(-3., -5.),
                                        egui::vec2(7., 3.),
                                    ),
                                    1.,
                                    gold,
                                );
                                if folder_row.clicked() {
                                    if !self.collapsed.insert(gid) {
                                        self.collapsed.remove(&gid);
                                    }
                                    self.selected.clear();
                                }
                                ui.weak(format!("{} members", g.members.len()));
                                ui.label("");
                                ui.add_enabled_ui(enabled, |ui| {
                                    let old =
                                        self.active.and_then(|id| g.subscribers.get(&id).copied());
                                    let mut opt = old;
                                    egui::ComboBox::from_id_salt(gid)
                                        .selected_text(old.map_or("", |o| &g.options[&o].name))
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut opt, None, "(Fitted)");
                                            for (&id, o) in &g.options {
                                                ui.selectable_value(&mut opt, Some(id), &o.name);
                                            }
                                        });
                                    if old != opt
                                        && let Some(variant) = self.active
                                    {
                                        *cmd = Some(group_command(GroupEdit::Subscribe {
                                            group: gid,
                                            variant,
                                            option: opt,
                                        }));
                                    }
                                });
                                ui.weak(
                                    self.comparison
                                        .and_then(|id| g.subscribers.get(&id))
                                        .map_or("", |id| &g.options[id].name),
                                );
                                if population::drift(s, g).is_some() {
                                    ui.colored_label(
                                        Color32::LIGHT_RED,
                                        "Membership changed · see Groups",
                                    );
                                }
                                ui.end_row();
                            }
                            for r in rows.iter().filter(|r| {
                                owners.get(&r.id).copied() == folder && visible.contains(&r.id)
                            }) {
                                let id = r.id;
                                let p = parts.get(&id);
                                let current = self.selected.contains(&id);
                                let text = format!(
                                    "{}      {}",
                                    if folder.is_some() { "    " } else { "" },
                                    r.component.value
                                );
                                let left = ui.selectable_label(current, text);
                                let icon = left.rect.left_center()
                                    + egui::vec2(if folder.is_some() { 24. } else { 10. }, 0.);
                                for y in [-4., 0., 4.] {
                                    ui.painter().line_segment(
                                        [icon + egui::vec2(-6., y), icon + egui::vec2(6., y)],
                                        Stroke::new(1., Color32::LIGHT_GRAY),
                                    );
                                }
                                ui.painter().rect_filled(
                                    Rect::from_center_size(icon, egui::vec2(8., 12.)),
                                    1.,
                                    Color32::from_rgb(88, 140, 208),
                                );
                                let des = ui.selectable_label(current, &r.designator);
                                for response in [left, des] {
                                    if response.double_clicked() {
                                        *locate = Some((id, true))
                                    } else if response.clicked() {
                                        self.select(ui, id, &visible)
                                    }
                                    if response.secondary_clicked() && !self.selected.contains(&id)
                                    {
                                        self.selected = [id].into();
                                    }
                                    response.context_menu(|ui| {
                                        ui.add_enabled_ui(enabled, |ui| {
                                            ui.menu_button("Set Selected As", |ui| {
                                                variation_menu(
                                                    ui,
                                                    &self.selected,
                                                    direct,
                                                    &mut change,
                                                    &mut alternate,
                                                )
                                            });
                                            if !self.group_mode
                                                && ui.button("All instances…").clicked()
                                            {
                                                all = Some(r.package_id);
                                                ui.close()
                                            }
                                        });
                                        if ui.button("Cross Probe").clicked() {
                                            *locate = Some((id, true));
                                            ui.close()
                                        }
                                    });
                                }
                                if let Some(board_dnp) = r.board_dnp
                                    && board_dnp != r.component.part_options.dnp
                                {
                                    ui.weak(format!(
                                        "{} · PCB {}",
                                        label(r, None),
                                        if board_dnp { "Not Fitted" } else { "Fitted" }
                                    ));
                                } else {
                                    ui.weak(label(r, None));
                                }
                                let inherited = direct.get(&id).is_none_or(|p| {
                                    !p.not_fitted && !p.refit && p.alternate.is_none()
                                });
                                let text = egui::RichText::new(label(r, p));
                                let cell = ui
                                    .add_enabled_ui(enabled, |ui| {
                                        egui::ComboBox::from_id_salt(("population", id))
                                            .width(130.)
                                            .selected_text(if inherited {
                                                text.weak()
                                            } else {
                                                text.strong()
                                            })
                                            .show_ui(ui, |ui| {
                                                variation_menu(
                                                    ui,
                                                    &self.selected,
                                                    direct,
                                                    &mut change,
                                                    &mut alternate,
                                                )
                                            })
                                            .response
                                    })
                                    .inner;
                                if (cell.clicked() || cell.secondary_clicked())
                                    && !self.selected.contains(&id)
                                {
                                    self.selected = [id].into();
                                    self.anchor = Some(id);
                                }
                                egui::Popup::context_menu(&cell)
                                    .id(cell.id.with("variation_context"))
                                    .show(|ui| {
                                        ui.menu_button("Set Selected As", |ui| {
                                            variation_menu(
                                                ui,
                                                &self.selected,
                                                direct,
                                                &mut change,
                                                &mut alternate,
                                            )
                                        });
                                    });
                                if !self.group_mode {
                                    ui.label(label(r, compared.get(&id)));
                                }
                                ui.weak(&r.path);
                                ui.end_row();
                            }
                        }
                    });
            });
        if let Some(package) = all {
            self.editor_scope = None;
            self.filter.clear();
            self.differences = false;
            self.collapsed.clear();
            self.selected = rows
                .iter()
                .filter(|r| r.package_id == package)
                .map(|r| r.id)
                .collect();
            self.message = format!(
                "All instances · {} · choose a change to review",
                names(rows, &self.selected)
            );
            return;
        }
        if alternate {
            self.choosing = self.selected.iter().next().copied()
        }
        if let Some(edit) = change {
            self.change(s, rows, self.selected.clone(), edit, cmd);
            return;
        }
        let selected = rows
            .iter()
            .filter(|r| self.selected.contains(&r.id))
            .collect::<Vec<_>>();
        if selected.len() != 1 || !self.selected.iter().any(|id| Some(*id) == self.choosing) {
            self.choosing = None
        }
        if selected.is_empty() {
            ui.weak("Select a component to edit its parameters.");
            return;
        }
        let first = selected[0];
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            let fit = label(first, parts.get(&first.id));
            ui.strong(
                if selected.iter().all(|r| label(r, parts.get(&r.id)) == fit) {
                    fit
                } else {
                    "<mixed>".into()
                },
            );
            ui.add_enabled_ui(enabled, |ui| {
                ui.menu_button("Set Selected As", |ui| {
                    variation_menu(ui, &self.selected, direct, &mut action, &mut alternate)
                });
                if ui
                    .add_enabled(
                        selected.iter().any(|r| direct.contains_key(&r.id)),
                        egui::Button::new("Reset to Base"),
                    )
                    .clicked()
                {
                    action = Some(VariationEdit::Reset)
                }
            });
            if selected.len() == 1 {
                if ui.button("Locate on Schematic").clicked() {
                    *locate = Some((first.id, true))
                }
                if ui
                    .add_enabled(
                        s.pcb
                            .components
                            .iter()
                            .any(|p| p.source_component_id == first.id),
                        egui::Button::new("Locate on PCB"),
                    )
                    .clicked()
                {
                    *locate = Some((first.id, false))
                }
            }
        });
        if alternate {
            self.choosing = Some(first.id)
        }
        let inherited =
            inherited_fields(groups, self.active.filter(|_| !self.group_mode), &selected);
        let origin =
            |owners: &BTreeSet<String>| owners.iter().cloned().collect::<Vec<_>>().join(", ");
        for key in ["Fitted", "Alternate Part"] {
            if let Some(owners) = inherited.get(key) {
                ui.weak(format!("{key} inherited from {}", origin(owners)));
            }
        }
        let preview = option.map(|o| AssemblyVariant {
            name: String::new(),
            description: String::new(),
            vary_paste: false,
            parts: o.parts.clone(),
        });
        let context = if self.group_mode {
            preview.as_ref()
        } else {
            active
        };
        if let Some(r) = rows.iter().find(|r| Some(r.id) == self.choosing) {
            ui.strong(format!("{} · Alternate Part", r.designator));
            ui.weak("Only approved choices with identical symbol, pin map and footprint. Review the effective demand in ActiveBOM.");
            let choices = population::alternatives(s, context, &r.component);
            if choices.is_empty() {
                if !population::population(
                    context,
                    r.id,
                    &r.component.value,
                    r.component.part_options.dnp,
                )
                .0
                {
                    ui.label("Not Fitted · choose Fitted before selecting an alternate.");
                } else {
                    ui.label("No compatible approved choices.");
                }
            }
            for a in choices {
                if ui
                    .button(format!("{} · {}", a.manufacturer, a.mpn))
                    .clicked()
                {
                    action = Some(VariationEdit::Alternate(Some(a)))
                }
            }
            if ui
                .add_enabled(
                    direct.get(&r.id).is_some_and(|p| p.alternate.is_some()),
                    egui::Button::new("Clear alternate"),
                )
                .clicked()
            {
                action = Some(VariationEdit::Alternate(None))
            }
            if ui.button("Cancel").clicked() {
                self.choosing = None
            }
            if let Some(edit) = action {
                self.change(s, rows, [r.id].into(), edit, cmd)
            }
            return;
        }
        if let Some(a) = parts.get(&first.id).and_then(|p| p.alternate.as_ref()) {
            ui.label(format!(
                "{} · {} {}",
                population::alternate_status(s, context, &first.component, a),
                a.manufacturer,
                a.mpn
            ));
        }
        if ui
            .selectable_label(
                self.expanded,
                format!(
                    "{}  Parameter · {}",
                    if self.expanded { "−" } else { "+" },
                    names(rows, &self.selected)
                ),
            )
            .clicked()
        {
            self.expanded = !self.expanded;
        }
        if self.expanded {
            let mut fields = BTreeSet::from(["Comment".to_owned()]);
            for r in &selected {
                fields.extend(r.parameters.keys().cloned());
                for map in [parts, compared] {
                    if let Some(p) = map.get(&r.id) {
                        fields.extend(p.parameters.keys().cloned());
                    }
                }
            }
            egui::Grid::new("variant parameter values")
                .striped(true)
                .show(ui, |ui| {
                    ui.strong("Parameter Name");
                    ui.strong("Base value");
                    ui.strong(heading);
                    ui.strong("Compare");
                    ui.end_row();
                    for key in fields {
                        let value = |map: &BTreeMap<Id, PartVariation>| {
                            mixed(selected.iter().map(|r| field(r, map.get(&r.id), &key)))
                        };
                        let v = value(parts);
                        if ui.selectable_label(self.parameter == key, &key).clicked() {
                            self.parameter = key.clone();
                            self.value = if matches!(v.as_str(), "<mixed>" | "<blank>" | "—") {
                                String::new()
                            } else {
                                v.clone()
                            };
                        }
                        ui.weak(value(&empty));
                        if let Some(owners) = inherited.get(&key) {
                            ui.weak(format!("{v} · inherited from {}", origin(owners)));
                        } else if selected
                            .iter()
                            .any(|r| direct.get(&r.id).is_some_and(|p| has_field(p, &key)))
                        {
                            ui.label(v);
                        } else {
                            ui.weak(format!("{v} · inherited"));
                        }
                        ui.weak(value(compared));
                        ui.end_row();
                    }
                });
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.parameter)
                        .desired_width(136.)
                        .hint_text("Parameter name"),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.value)
                        .desired_width(170.)
                        .hint_text("Value (may be blank)"),
                );
                for (title, value) in [
                    ("Set", Some(self.value.clone())),
                    ("Reset to Inherited", None),
                ] {
                    if ui
                        .add_enabled(
                            enabled
                                && !self.parameter.is_empty()
                                && if value.is_some() {
                                    !inherited.contains_key(&self.parameter)
                                } else {
                                    selected.iter().any(|r| {
                                        direct
                                            .get(&r.id)
                                            .is_some_and(|p| has_field(p, &self.parameter))
                                    })
                                },
                            egui::Button::new(title),
                        )
                        .clicked()
                    {
                        action = Some(if self.parameter == "Comment" {
                            VariationEdit::Comment(value)
                        } else {
                            VariationEdit::Parameter {
                                name: self.parameter.clone(),
                                value,
                            }
                        });
                    }
                }
            });
        }
        if let Some(edit) = action {
            self.change(s, rows, self.selected.clone(), edit, cmd)
        }
    }
}

#[test]
fn variant_occurrences_inherited_fields_identify_the_owning_option() -> anyhow::Result<()> {
    use eda_model::project::GroupOption;
    let (state, _) = eda_engine::kicad_project::convert_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/variant_channels/Dual.kicad_pro"),
    )?;
    let rows = population::rows(&state);
    let row = rows.iter().find(|r| r.designator == "D2").unwrap();
    let variant = Id::new_v4();
    let opt = Id::new_v4();
    let p = PartVariation {
        not_fitted: true,
        parameters: [("Finish".into(), "".into())].into(),
        ..Default::default()
    };
    let groups = BTreeMap::from([(
        Id::new_v4(),
        VariantGroup {
            name: "Right".into(),
            source: GroupSource::SheetSymbol(row.tab.unwrap()),
            members: [(row.id, row.binding.clone())].into(),
            options: [(
                opt,
                GroupOption {
                    name: "Outdoor".into(),
                    parts: [(row.id, p)].into(),
                },
            )]
            .into(),
            subscribers: [(variant, opt)].into(),
        },
    )]);
    let inherited = inherited_fields(&groups, Some(variant), &[row]);
    assert_eq!(inherited["Finish"], ["Right / Outdoor".into()].into());
    assert_eq!(inherited["Fitted"], inherited["Finish"]);
    assert!(!inherited.contains_key("Comment"));
    assert!(inherited_fields(&groups, None, &[row]).is_empty());
    Ok(())
}
