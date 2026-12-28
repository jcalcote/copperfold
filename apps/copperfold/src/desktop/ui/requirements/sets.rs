//! Stage scope changes together. Only the outer draft owns history and writes
//! to the engine, including after a shared definition has been reviewed.
use super::*;
use eda_model::Layer;

#[derive(Default)]
pub(super) struct Studio {
    pub stack: Option<req::Stack>,
    pub scopes: BTreeMap<Id, Scope>,
    pub sets: BTreeMap<Id, Group>,
    pub active_layer: Option<Layer>,
    pub drawing: Option<Layer>,
    pub range: Option<String>,
    pub keyboard: bool,
    pub custom: bool,
    pub collapsed: bool,
    pub anchor: Option<usize>,
    pub dragging: bool,
    pub dialog: Option<Dialog>,
    pub comment: Option<(Vec<Id>, String)>,
}
#[derive(Clone)]
pub(super) struct Scope {
    pub kind: &'static str,
    pub group: Group,
    legacy: Option<Id>,
}
impl Scope {
    fn write(&self, rows: &mut Vec<Constraint>, id: Id, mut group: Group) {
        if group.layers.is_empty() {
            group.stack = None;
        }
        rows.retain(|r| {
            !(Some(r.scope_id) == self.legacy
                && matches!(r.scope_kind.as_str(), "net" | "project")
                && WIDTH.contains(&r.rule_id.as_str()))
        });
        let old = rows
            .iter()
            .position(|r| r.scope_id == id && r.rule_id == req::GROUP);
        if self.kind != "class" && group.empty() && group.comment.is_empty() {
            if let Some(i) = old {
                rows.remove(i);
            }
        } else if let Some(i) = old {
            rows[i].value = serde_json::to_string(&group).unwrap();
        } else {
            let mut row = group.row(id, false);
            row.scope_kind = self.kind.into();
            rows.push(row);
        }
    }
}
pub(super) enum Dialog {
    Create(Id, String, bool),
    Assign(Vec<Id>, Option<Id>),
    Remove(Vec<Id>),
    Delete(Id),
    Edit(Id, Vec<(Option<Layer>, [String; 3])>, bool),
    List(Option<Id>),
}
impl Studio {
    pub fn load(&mut self, s: &ProjectState, rows: &[Constraint], nets: &BTreeMap<Id, String>) {
        self.scopes.clear();
        self.sets.clear();
        self.stack = req::Stack::linked(s).filter(|_| s.manifest.managed() == Some(true));
        let project = s.manifest.id;
        self.scopes.insert(
            project,
            Scope {
                kind: "project",
                group: Group {
                    name: "All Nets".into(),
                    ..Default::default()
                },
                legacy: Some(project),
            },
        );
        for (&id, name) in nets {
            self.scopes.insert(
                id,
                Scope {
                    kind: "source_net",
                    group: Group {
                        name: name.clone(),
                        nets: vec![id],
                        ..Default::default()
                    },
                    legacy: s.pcb.nets.iter().find(|n| n.name == *name).map(|n| n.id),
                },
            );
        }
        for row in rows {
            if let Some(mut g) = req::group(row) {
                match row.scope_kind.as_str() {
                    req::SET => {
                        self.sets.insert(row.scope_id, g);
                    }
                    "class" => {
                        self.scopes.insert(
                            row.scope_id,
                            Scope {
                                kind: "class",
                                group: g,
                                legacy: None,
                            },
                        );
                    }
                    _ => {
                        if let Some(scope) = self.scopes.get_mut(&row.scope_id) {
                            g.name.clone_from(&scope.group.name);
                            scope.group = g;
                        }
                    }
                }
            }
        }
        for row in rows {
            if let Some(i) = WIDTH.iter().position(|k| *k == row.rule_id)
                && let Some(scope) = self
                    .scopes
                    .values_mut()
                    .find(|scope| scope.legacy == Some(row.scope_id))
            {
                scope.group.width[i] = req::number(row);
            }
        }
    }
    pub fn write_cell(&self, rows: &mut Vec<Constraint>, id: Id, i: usize, v: Option<i64>) -> bool {
        let Some(scope) = self.scopes.get(&id) else {
            return false;
        };
        let mut g = scope.group.clone();
        g.set_cell(self.active_layer, i, v);
        if !g.layers.is_empty() {
            g.stack.clone_from(&self.stack);
        }
        scope.write(rows, id, g);
        true
    }
    fn edit(&mut self, id: Id, mm: bool) {
        let g = &self.sets[&id];
        let cells = std::iter::once(None)
            .chain(
                self.stack
                    .iter()
                    .flat_map(|s| s.layers.iter().filter(|x| x.1).map(|x| Some(x.0))),
            )
            .map(|l| {
                (
                    l,
                    g.local(l)
                        .map(|v| v.map_or(String::new(), |v| length(v, mm))),
                )
            })
            .collect();
        self.dialog = Some(Dialog::Edit(id, cells, mm));
    }
    fn subscribers(&self, id: Id) -> Vec<Id> {
        self.scopes
            .iter()
            .filter_map(|(k, s)| (s.group.set == Some(id)).then_some(*k))
            .collect()
    }
    fn names(&self, ids: &[Id]) -> String {
        ids.iter()
            .filter_map(|id| self.scopes.get(id))
            .map(|s| s.group.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
    fn assign(&self, rows: &mut Vec<Constraint>, ids: &[Id], set: Option<Id>, remove: bool) {
        for id in ids {
            let scope = &self.scopes[id];
            let mut g = scope.group.clone();
            if set.is_none() && !remove {
                g.materialize(rows);
            } else {
                g.width = [None; 3];
                g.layers.clear();
                g.set = set;
            }
            scope.write(rows, *id, g);
        }
    }
    pub fn selector(&mut self, ui: &mut egui::Ui, ids: &[Id]) {
        let checked = |set| ids.iter().all(|id| self.scopes[id].group.set == set);
        if ui
            .checkbox(&mut checked(None), "Not Selected")
            .on_hover_text("Detach and keep set values as custom widths")
            .clicked()
        {
            self.dialog = Some(Dialog::Assign(ids.to_vec(), None));
            ui.close();
        }
        for (&id, g) in &self.sets {
            if ui.checkbox(&mut checked(Some(id)), &g.name).clicked() {
                self.dialog = Some(Dialog::Assign(ids.to_vec(), Some(id)));
                ui.close();
            }
        }
    }
    pub fn menu(&mut self, ui: &mut egui::Ui, ids: &[Id]) {
        if self.stack.is_none() || ids.is_empty() {
            return;
        }
        if ui
            .add_enabled(ids.len() == 1, egui::Button::new("Save as Constraint Set…"))
            .clicked()
        {
            self.dialog = Some(Dialog::Create(ids[0], String::new(), true));
            ui.close();
        }
        ui.menu_button("Select Constraint Set", |ui| self.selector(ui, ids));
        if ui.button("Remove Width rule…").clicked() {
            self.dialog = Some(Dialog::Remove(ids.to_vec()));
            ui.close();
        }
    }
    pub fn detail(&mut self, ui: &mut egui::Ui, ids: &[Id], mm: bool) {
        let set = self.scopes[&ids[0]].group.set;
        let same = ids.iter().all(|id| self.scopes[id].group.set == set);
        let label = if !same {
            "Mixed"
        } else {
            set.and_then(|k| self.sets.get(&k))
                .map_or("Not Selected", |g| g.name.as_str())
        };
        ui.label("Constraint Set");
        egui::ComboBox::from_id_salt("link")
            .selected_text(label)
            .show_ui(ui, |ui| self.selector(ui, ids));
        if let Some(id) = set
            && same
            && edit_button(ui)
                .on_hover_text("Edit shared widths for every subscriber")
                .clicked()
        {
            self.edit(id, mm);
        }
        ui.menu_button("Width", |ui| self.menu(ui, ids));
    }
    pub fn comments(&mut self, ui: &mut egui::Ui, rows: &mut Vec<Constraint>, ids: &[Id]) {
        let initial = &self.scopes[&ids[0]].group.comment;
        let mixed = ids
            .iter()
            .any(|id| self.scopes[id].group.comment != *initial);
        let mut text = self
            .comment
            .as_ref()
            .map(|x| x.1.clone())
            .unwrap_or_else(|| {
                if mixed {
                    String::new()
                } else {
                    initial.clone()
                }
            });
        ui.horizontal_wrapped(|ui| {
            ui.label(if ids.len() == 1 {
                format!("Comment · {}", self.scopes[&ids[0]].group.name)
            } else {
                format!("Comment · {} scopes", ids.len())
            });
            let r = ui.add(
                egui::TextEdit::singleline(&mut text)
                    .id_salt(("comments", ids))
                    .hint_text(if mixed {
                        "Mixed comments"
                    } else {
                        "Width comment"
                    })
                    .desired_width((ui.available_width() - 200.).clamp(100., 440.)),
            );
            if r.changed() {
                self.comment = Some((ids.to_vec(), text.clone()));
            }
            let apply = ui
                .add_enabled(self.comment.is_some(), egui::Button::new("Apply"))
                .clicked();
            let clear = ui.button("Clear").clicked();
            if apply || clear {
                for id in ids {
                    let scope = &self.scopes[id];
                    let mut g = scope.group.clone();
                    g.comment = if clear { String::new() } else { text.clone() };
                    scope.write(rows, *id, g);
                }
                self.comment = None;
            }
            if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.comment = None;
            }
        });
    }
    pub fn dialogs(
        &mut self,
        ctx: &egui::Context,
        s: &ProjectState,
        rows: &mut Vec<Constraint>,
        mm: bool,
    ) {
        let Some(mut action) = self.dialog.take() else {
            return;
        };
        let mut close = false;
        surface::dialog(ctx, "Width Constraint Sets").show(ctx, |ui| {
            ui.set_width((ui.ctx().content_rect().width() - 50.).clamp(240., 510.));
            egui::ScrollArea::both()
                .max_height((ui.ctx().content_rect().height() - 120.).max(100.))
                .show(ui, |ui| {
                    self.dialog_body(ui, s, rows, mm, &mut action, &mut close);
                });
            close |=
                ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
        });
        if !close {
            self.dialog = Some(action);
        }
    }
    fn dialog_body(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        rows: &mut Vec<Constraint>,
        mm: bool,
        action: &mut Dialog,
        close: &mut bool,
    ) {
        match action {
            Dialog::Create(id, name, focus) => {
                ui.heading("New Constraint Set");
                let scope = &self.scopes[id];
                let mut g = scope.group.clone();
                g.materialize(rows);
                ui.label(format!("Save {} widths and link this scope.", g.name));
                let response = ui.text_edit_singleline(name);
                if std::mem::take(focus) {
                    response.request_focus();
                }
                let name = name.trim();
                if g.empty() {
                    ui.colored_label(Color32::LIGHT_RED, "Enter at least one custom width first.");
                } else if name.is_empty()
                    || self
                        .sets
                        .values()
                        .any(|g| g.name.to_lowercase() == name.to_lowercase())
                {
                    ui.colored_label(Color32::LIGHT_RED, "Enter a unique, nonempty name.");
                } else if ui.button("Create").clicked()
                    || (response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    let key = Id::new_v4();
                    let mut row = Group {
                        name: name.into(),
                        width: g.width,
                        layers: g.layers,
                        stack: self.stack.clone(),
                        ..Default::default()
                    }
                    .row(key, false);
                    row.scope_kind = req::SET.into();
                    rows.push(row);
                    self.assign(rows, &[*id], Some(key), false);
                    *close = true;
                }
            }
            Dialog::Assign(ids, set) => {
                ui.heading("Select Constraint Set");
                ui.label(self.names(ids));
                ui.label(set.map_or(
                    "Not Selected · keep contributing widths as custom values.".into(),
                    |id| {
                        format!(
                            "Replace custom widths and links with {}. Comments stay local.",
                            self.sets[&id].name
                        )
                    },
                ));
                if ui.button("Apply").clicked() {
                    self.assign(rows, ids, *set, false);
                    *close = true;
                }
            }
            Dialog::Remove(ids) => {
                ui.heading("Remove Width rule");
                ui.label(format!(
                    "Clear overrides and links for {} to inherit. Keep comments.",
                    self.names(ids)
                ));
                if ui.button("Remove").clicked() {
                    self.assign(rows, ids, None, true);
                    *close = true;
                }
            }
            Dialog::Delete(id) => {
                let ids = self.subscribers(*id);
                ui.heading(format!("Delete {}?", self.sets[id].name));
                ui.label(format!(
                    "Keep widths as custom values for {} users · {}",
                    ids.len(),
                    self.names(&ids)
                ));
                if ui.button("Delete").clicked() {
                    self.assign(rows, &ids, None, false);
                    rows.retain(|r| r.scope_id != *id);
                    *close = true;
                }
            }
            Dialog::List(selected) => {
                ui.heading("Properties · Constraint Sets");
                if self.sets.is_empty() {
                    ui.label("No Width sets. Right-click a scope with custom widths.");
                }
                for (&id, g) in &self.sets {
                    ui.selectable_value(selected, Some(id), &g.name);
                }
                if let Some(id) = *selected {
                    let g = &self.sets[&id];
                    ui.separator();
                    ui.strong(format!(
                        "{} · Width · {} users",
                        g.name,
                        self.subscribers(id).len()
                    ));
                    for (name, cells) in std::iter::once(("All layers".to_owned(), g.width))
                        .chain(g.layers.iter().map(|(l, w)| (s.pcb.board.title(*l), *w)))
                    {
                        ui.label(format!(
                            "{name} · {} {}",
                            cells
                                .map(|x| x.map_or("—".to_owned(), |v| length(v, mm)))
                                .join(" / "),
                            if mm { "mm" } else { "mil" }
                        ));
                    }
                    if edit_button(ui).clicked() {
                        self.edit(id, mm);
                        *close = true;
                    }
                    if delete_button(ui).clicked() {
                        self.dialog = Some(Dialog::Delete(id));
                        *close = true;
                    }
                }
            }
            Dialog::Edit(id, entries, metric) => {
                let mut g = self.sets[id].clone();
                let ids = self.subscribers(*id);
                ui.heading(format!(
                    "Edit {} · Width ({})",
                    g.name,
                    if *metric { "mm" } else { "mil" }
                ));
                ui.label(format!("Save updates {} subscribers, including hidden rows. Local overrides stay unchanged. {}",ids.len(),self.names(&ids)));
                let mut error = None;
                egui::Grid::new("edit set widths").show(ui, |ui| {
                    for k in ["Scope", "Min", "Preferred", "Max"] {
                        ui.strong(k);
                    }
                    ui.end_row();
                    for (l, texts) in entries {
                        let title=l.map_or("All layers".to_owned(), |l| s.pcb.board.title(l));
                        ui.label(&title);
                        let mut fields=Vec::new();
                        for (i, t) in texts.iter_mut().enumerate() {
                            fields.push(ui.add(egui::TextEdit::singleline(t).desired_width(85.)).rect);
                            let v = parse_length(
                                t.trim(),
                                if *metric { Unit::Millimeter } else { Unit::Mil },
                            )
                            .ok();
                            if !t.trim().is_empty() && v.is_none_or(|v|!req::valid_width([Some(v),None,None])){
                                error.get_or_insert_with(||format!("{} · {title} · {} Width needs a positive, representable length",g.name,["Minimum","Preferred","Maximum"][i]));
                                invalid_cell(ui,fields[i]);
                            }
                            g.set_cell(*l, i, v);
                        }
                        let values=g.contributions(&[],*l).map(|v|v.map(|x|x.0));
                        if !req::valid_width(values){
                            for (i,rect) in fields.into_iter().enumerate(){if values[i].is_some(){invalid_cell(ui,rect);}}
                            let [a,b,c]=values;
                            let reason=if a.zip(b).is_some_and(|(x,y)|x>y){"Preferred Width is below Minimum Width"}else if b.zip(c).is_some_and(|(x,y)|x>y){"Preferred Width exceeds Maximum Width"}else{"Minimum Width exceeds Maximum Width"};
                            error.get_or_insert_with(||format!("{} · {title} · {reason}",g.name));
                        }
                        ui.end_row();
                    }
                });
                let mut trial = s.clone();
                trial.manifest.constraints = rows.clone();
                let next = &mut trial.manifest.constraints;
                next.iter_mut().find(|r| r.scope_id == *id).unwrap().value =
                    serde_json::to_string(&g).unwrap();
                if let Some(error) = error {
                    ui.colored_label(Color32::LIGHT_RED, error);
                } else if g.empty() {
                    ui.colored_label(
                        Color32::LIGHT_RED,
                        "Supply positive dimensions and at least one width.",
                    );
                } else if let Err(e) = req::validate_source(&trial) {
                    ui.colored_label(Color32::LIGHT_RED, e);
                } else if ui.button("Save").clicked() {
                    *rows = trial.manifest.constraints;
                    *close = true;
                }
            }
        }
    }
}
fn edit_button(ui: &mut egui::Ui) -> egui::Response {
    let r = ui.button("     Edit Set");
    let c = r.rect.left_center() + egui::vec2(10., 0.);
    let v = egui::vec2(4., -4.);
    ui.painter()
        .line_segment([c - v, c + v], egui::Stroke::new(3., Color32::GOLD));
    ui.painter().circle_filled(c - v * 1.45, 1., Color32::WHITE);
    r
}
fn delete_button(ui: &mut egui::Ui) -> egui::Response {
    let r = ui.button("     Delete Set…");
    let c = r.rect.left_center() + egui::vec2(10., 1.);
    let pen = egui::Stroke::new(1., Color32::WHITE);
    ui.painter().rect_stroke(
        egui::Rect::from_center_size(c, egui::vec2(7., 8.)),
        0.,
        pen,
        egui::StrokeKind::Inside,
    );
    ui.painter()
        .line_segment([c + egui::vec2(-5., -6.), c + egui::vec2(5., -6.)], pen);
    r
}

fn invalid_cell(ui: &egui::Ui, rect: egui::Rect) {
    ui.painter().rect_stroke(
        rect,
        1.,
        egui::Stroke::new(1., Color32::LIGHT_RED),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_set_names_layer_and_field_without_applying_the_edit() {
        let mut state = eda_engine::fixture::power_io();
        state.manifest.set_workflow(true);
        let key = Id::new_v4();
        let mut row = Group {
            name: "Power".into(),
            stack: Some(req::Stack::new(&state.pcb)),
            width: [None, None, Some(eda_model::Microns::whole(500).native())],
            ..Default::default()
        }
        .row(key, false);
        row.scope_kind = req::SET.into();
        let mut rows = vec![row.clone()];
        let mut studio = Studio::default();
        studio.load(&state, &rows, &req::nets(&state));
        studio.edit(key, true);
        let mut action = studio.dialog.take().unwrap();
        let Dialog::Edit(_, layers, _) = &mut action else {
            unreachable!()
        };
        layers[1].1[1] = "0.8".into();
        let ctx = egui::Context::default();
        let mut visible = false;
        for _ in 0..3 {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                studio.dialog_body(ui, &state, &mut rows, true, &mut action, &mut false);
            });
            output.textures_delta.clear();
            visible=output.shapes.iter().any(|shape|matches!(&shape.shape,egui::epaint::Shape::Text(t) if t.galley.text().contains("Power · Top Layer · Preferred Width exceeds Maximum Width")));
        }
        assert!(visible);
        assert_eq!(rows, [row]);
    }
}
