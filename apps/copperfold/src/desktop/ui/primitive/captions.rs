use super::*;
use eda_model::{captions::Context, schematic::TextAnchor::*};
fn name(o: &Primitive) -> &str {
    match o.caption.as_ref().map(|c| c.field.as_str()) {
        Some("Value") => "Comment",
        Some("") | None => "String",
        Some(s) => s,
    }
}
pub(super) fn resolve(s: &ProjectState, p: &mut Primitive) {
    if p.caption.is_some() {
        let result = Context::new(&s.pcb).resolve(p);
        if let Some(c) = &mut p.caption {
            c.display = result;
        }
    }
}
pub(super) fn fields(ui: &mut egui::Ui, s: &ProjectState, o: &mut Primitive) {
    let title = name(o);
    ui.strong(title);
    let c = o.caption.get_or_insert_with(Default::default);
    ui.horizontal_wrapped(|ui| {
        let mut visible = !c.hidden;
        if ui.checkbox(&mut visible, "Visible").changed() {
            c.hidden = !visible
        }
        ui.selectable_value(&mut c.kicad, false, "Native");
        ui.selectable_value(&mut c.kicad, true, "KiCad");
    });
    if let Some(source) = &c.original {
        ui.small(format!("KiCad source · {source}"));
        if ui.link("Restore source").clicked() {
            o.text.clone_from(source);
            c.kicad = true;
        }
    }
    ui.add(
        egui::TextEdit::multiline(&mut o.text)
            .id_salt(("pcb_text", o.id))
            .desired_rows(1)
            .desired_width(f32::INFINITY),
    );
    if c.unsupported.is_some()
        && ui
            .button("Replace unsupported styling with Stroke")
            .clicked()
    {
        c.unsupported = None;
        c.kicad = false;
    }
    let context = Context::new(&s.pcb);
    let display = context.resolve(o);
    match &display {
        Ok(value) => {
            ui.label(format!("Result · {value}"));
        }
        Err(e) => {
            ui.colored_label(Color32::YELLOW, context.describe(o, e));
        }
    }
    let c = o.caption.as_mut().unwrap();
    c.display = display;
    ui.horizontal_wrapped(|ui| {
        for (key, label) in [(Start, "Left"), (Center, "Center"), (End, "Right")] {
            ui.selectable_value(&mut c.horizontal, key, label);
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (key, label) in [(Start, "Top"), (Center, "Middle"), (End, "Bottom")] {
            ui.selectable_value(&mut c.vertical, key, label);
        }
    });
    ui.checkbox(&mut c.upright, "Keep upright");
    ui.small("Stroke font · 0 follows height");
    length(ui, "Character width", &mut c.advance);
    if !o.hidden_text()
        && !o.points.is_empty()
        && o.valid()
        && o.face != Face::Mechanical
        && eda_engine::legend::clipped(&s.pcb, o)
    {
        ui.colored_label(Color32::YELLOW, "Silkscreen clipped at board edge");
    }
}

impl DesktopApp {
    pub(in crate::desktop::ui) fn text_children(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        owner: Option<Id>,
    ) {
        for p in s
            .pcb
            .board
            .primitives
            .iter()
            .filter(|p| p.caption.is_some() && p.caption_owner() == owner)
        {
            ui.push_id(p.id, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut visible = !p.hidden_text();
                    if ui
                        .add_enabled(!p.locked, egui::Checkbox::without_text(&mut visible))
                        .on_hover_text("Visible")
                        .changed()
                    {
                        let mut item = p.clone();
                        item.caption.as_mut().unwrap().hidden = !visible;
                        self.commit_primitive(Some(p.id), Some(item));
                    }
                    let preview = p.lettering().chars().take(32).collect::<String>();
                    if ui.link(format!("{} · {preview}", name(p))).clicked() {
                        self.picked_primitive(p.id);
                    }
                    if p.locked {
                        ui.small("Locked");
                    }
                });
            });
        }
    }
    pub(in crate::desktop::ui) fn text_parameters(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        let params = &s.pcb.board.parameters;
        let mut action = None;
        ui.collapsing("PCB text parameters", |ui| {
            let (original, draft) = self
                .primitive
                .parameters
                .get_or_insert_with(|| (params.clone(), params.clone()));
            if original != params {
                original.clone_from(params);
                draft.clone_from(params);
            }
            ui.small("Applies to every dependent string");
            for (label, map) in [("Project", &mut draft.project), ("Board", &mut draft.board)] {
                if map.is_empty() {
                    continue;
                }
                ui.strong(label);
                for (key, value) in map {
                    ui.label(key);
                    ui.add(
                        egui::TextEdit::singleline(value)
                            .id_salt(("pcb_source", s.pcb.id, label, key))
                            .desired_width(f32::INFINITY),
                    );
                }
            }
            let (key, value) = &mut self.primitive.new_parameter;
            ui.add(egui::TextEdit::singleline(key).hint_text("New project variable"));
            ui.add(egui::TextEdit::singleline(value).hint_text("Value"));
            if ui
                .add_enabled(
                    !key.trim().is_empty() && !draft.project.contains_key(key),
                    egui::Button::new("Add variable"),
                )
                .clicked()
            {
                draft
                    .project
                    .insert(std::mem::take(key), std::mem::take(value));
            }
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(draft != params, egui::Button::new("Apply parameters"))
                    .clicked()
                {
                    action = Some(Command::TextParameters {
                        previous: original.clone(),
                        parameters: draft.clone(),
                    });
                }
                if ui.button("Reset").clicked() {
                    draft.clone_from(params)
                }
            });
        });
        if let Some(cmd) = action
            && self.execute_result(cmd)
        {
            self.primitive = Default::default();
        }
    }
}

pub(super) fn parent(ui: &mut egui::Ui, s: &ProjectState, p: &Primitive) -> Option<Id> {
    let id = p.caption_owner()?;
    let owner = s.pcb.components.iter().find(|c| c.id == id)?;
    ui.strong("Parameter");
    let link = ui.link(format!("Parent · {}", owner.designator));
    if name(p) == "Comment"
        && let Some((part, _, _)) = eda_engine::channels::occurrences(&s.schematic)
            .find(|(_, id, _)| *id == owner.source_component_id)
    {
        ui.colored_label(
            if part.value != p.lettering() {
                Color32::YELLOW
            } else {
                ui.visuals().text_color()
            },
            format!(
                "Schematic Value · {}. PCB Comment stays independent.",
                part.value
            ),
        );
    }
    link.clicked().then_some(id)
}
