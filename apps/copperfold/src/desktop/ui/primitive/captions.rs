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
        && !o.copper_text()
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
        for p in s.pcb.board.primitives.iter().filter(|p| {
            (p.caption.is_some() || p.mark.is_some() && owner.is_some())
                && p.caption_owner() == owner
        }) {
            if p.mark.is_some() {
                if ui
                    .link(format!("Dimension · {}", p.value().unwrap_or_default()))
                    .clicked()
                {
                    self.locate_text(ui, p);
                    self.primitive.editing_owner = owner;
                }
                continue;
            }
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
                        self.locate_text(ui, p);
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
    ui.strong(if p.mark.is_some() {
        "Footprint dimension"
    } else {
        "Parameter"
    });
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

use eda_engine::captions::{pending, proposal};
use eda_model::captions::{Disposition, layer};

pub(in crate::desktop::ui) fn extents(p: &Primitive) -> (Point, Point) {
    let mut lo = p.points[0];
    let mut hi = lo;
    for q in artwork::size_handles(p) {
        lo.x = lo.x.min(q.x);
        lo.y = lo.y.min(q.y);
        hi.x = hi.x.max(q.x);
        hi.y = hi.y.max(q.y);
    }
    for l in eda_engine::legend::marks(p) {
        for q in [l.from, l.to] {
            lo.x = lo.x.min(q.x.floor() as i64);
            lo.y = lo.y.min(q.y.floor() as i64);
            hi.x = hi.x.max(q.x.ceil() as i64);
            hi.y = hi.y.max(q.y.ceil() as i64);
        }
    }
    let d = p.width + p.height.max(39370);
    (
        Point::new(lo.x - d, lo.y - d),
        Point::new(hi.x + d, hi.y + d),
    )
}
impl DesktopApp {
    fn lettering_in_view(&self, p: &Primitive) -> bool {
        let (Some(rect), Some(camera)) = (self.navigation.pcb_rect, self.pcb_camera) else {
            return false;
        };
        if self.pick_mask() & p.layers() == 0 {
            return false;
        }
        let visible = self.free.docks.unobscured(rect);
        let view = View {
            rect,
            camera,
            pcb_origin: None,
        };
        let (lo, hi) = extents(p);
        let pad = p.height.max(39370);
        visible.contains(view.screen(Point::new(lo.x + pad, lo.y + pad)))
            && visible.contains(view.screen(Point::new(hi.x - pad, hi.y - pad)))
    }
    fn locate_text(&mut self, ui: &egui::Ui, p: &Primitive) {
        self.reset_editor_interaction();
        if let Some(l) = p.face.signal_layer() {
            self.activate_layer(l)
        } else {
            self.annotation_visible[artwork::annotation(p)] = true;
        }
        self.picked_primitive(p.id);
        self.focused = None;
        self.fit_view = Some(FitTarget::Lettering(extents(p)));
        self.primitive.show_review = true;
        ui.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id)
            }
        });
        self.status = format!(
            "String · {} · {}",
            layer(p.face, false),
            p.lettering().lines().next().unwrap_or_default()
        );
    }
    pub(in crate::desktop::ui) fn copper_reviews(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        let pending: Vec<_> = s
            .pcb
            .board
            .primitives
            .iter()
            .filter(|p| pending(&s.pcb, p))
            .collect();
        if pending.is_empty() {
            return;
        }
        ui.colored_label(
            Color32::YELLOW,
            format!("Copper text review ({})", pending.len()),
        );
        for p in pending {
            let owner = p
                .caption_owner()
                .and_then(|id| s.pcb.components.iter().find(|c| c.id == id))
                .map_or("", |c| c.designator.as_str());
            let label = format!(
                "Locate · {} · {owner} {}",
                layer(p.face, false),
                p.value()
                    .filter(|_| p.copper_dimension())
                    .unwrap_or_else(|| p.lettering().chars().take(36).collect::<String>())
            );
            if ui
                .push_id(p.id, |ui| ui.add(egui::Link::new(label)).clicked())
                .inner
            {
                self.locate_text(ui, p);
            }
        }
    }

    pub(super) fn review_controls(&mut self, ui: &mut egui::Ui, s: &ProjectState) -> bool {
        let Some(p) = self
            .primitive
            .original
            .as_ref()
            .filter(|p| p.copper_text() || p.migrated_metal())
        else {
            return false;
        };
        let current = proposal(&s.pcb, p);
        let title = if p.copper_dimension() {
            "Dimension"
        } else {
            "String"
        };
        let header = ui.strong(format!("{title} · {}", layer(p.face, false)));
        if std::mem::take(&mut self.primitive.show_review) {
            header.scroll_to_me(Some(egui::Align::Min));
        }
        let dirty = self.primitive.pending_edit();
        if !dirty && ui.link("Locate on board").clicked() {
            let p = p.clone();
            self.locate_text(ui, &p);
            return true;
        }
        if p.migrated_metal() {
            ui.colored_label(Color32::YELLOW,"Independent Stroke glyphs. Exact source shape unknown. Metal may be added or lost.");
            if let Some(m) = &p.mark
                && let Some(record) = &m.source_record
            {
                ui.collapsing(format!("Source · {}", m.source_layer), |ui| {
                    ui.label("KiCad dimension in mm");
                    ui.label(record);
                });
            }
            if let Some(src) = p.caption.as_ref().and_then(|c| c.copper_source.as_ref()) {
                ui.collapsing(format!("Source · {}", layer(src.face, true)), |ui| {
                    ui.label(match &src.resolved {
                        Ok(v) => v,
                        Err(e) => e,
                    });
                    ui.label("KiCad source in mm · component anchors are local");
                    ui.label(&src.record);
                });
            }
        }
        if !p.migrated_metal() && current == eda_engine::captions::Proposal::Exterior {
            ui.label("Outside board · move inside or reassign before plotting");
        } else {
            ui.label(current.message());
        }
        if dirty {
            ui.label("Apply or cancel edits before review");
            return false;
        }
        if pending(&s.pcb, p) {
            if let Some(disposition) = current.decision() {
                let label = match disposition {
                    Disposition::Metal => "Use replacement copper",
                    Disposition::ExteriorNote => "Exclude metal and send as fabrication note",
                    Disposition::Exclude => "Confirm removal from copper",
                };
                let visible = disposition == Disposition::Exclude || self.lettering_in_view(p);
                if !visible {
                    ui.colored_label(
                        Color32::YELLOW,
                        "Use Locate on board to reveal the full string before review.",
                    );
                }
                if ui
                    .add_enabled(visible, egui::Button::new(label).wrap())
                    .clicked()
                {
                    let object_id = p.id;
                    if self.execute_result(Command::ReviewCopperText {
                        object_id,
                        disposition,
                    }) {
                        self.picked_primitive(object_id);
                        self.status = "Lettering reviewed · run DRC before release".into();
                    }
                    return true;
                }
            }
            ui.small("Plot blocked · review does not waive clearance");
        } else if p.migrated_metal() {
            ui.small("Reviewed · rerun DRC after edits");
        }
        self.copper_reviews(ui, s);
        false
    }
}

impl DesktopApp {
    /// Keep string grips independent of routed-copper selection. A multi-
    /// selection moves rigidly and never resizes just one member by accident.
    pub(super) fn text_group_gesture(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        painter: &egui::Painter,
        v: &View,
        s: &ProjectState,
    ) -> bool {
        let Some(first) = self.primitive.original.as_ref().filter(|p| p.copper_text()) else {
            return false;
        };
        if self.primitive.drag.is_some() || self.primitive.original != self.primitive.draft {
            return false;
        }
        let mask = self.pick_mask();
        let enabled = |o: &Primitive| {
            o.copper_text()
                && !o.hidden_text()
                && o.layers() & mask != 0
                && self.pcb_ui.filter.string
                && self.allows(o.id)
        };
        if !enabled(first)
            || self
                .primitive
                .group
                .iter()
                .any(|o| !enabled(o) || !s.pcb.board.primitives.contains(o))
        {
            self.primitive.group.clear();
            self.primitive.group_drag = None;
            return false;
        }
        if r.clicked()
            && ui.input(|i| i.modifiers.shift)
            && let Some(pos) = r.hover_pos()
            && let Some(o) = s
                .pcb
                .board
                .primitives
                .iter()
                .rev()
                .find(|o| enabled(o) && o.id != first.id && hit(o, v, pos))
        {
            if let Some(i) = self.primitive.group.iter().position(|p| p.id == o.id) {
                self.primitive.group.remove(i);
            } else {
                self.primitive.group.push(o.clone())
            }
            return true;
        }
        if self.primitive.group.is_empty() {
            return false;
        }
        if r.secondary_clicked() {
            self.primitive = Editor::default();
            return true;
        }
        let members = std::iter::once(first).chain(self.primitive.group.iter());
        if r.drag_started_by(egui::PointerButton::Primary)
            && let Some(pos) = ui.input(|i| i.pointer.press_origin())
            && members.clone().any(|o| hit(o, v, pos))
        {
            if members.clone().any(|o| o.locked) {
                self.status = "Unlock all selected strings before moving".into();
                return true;
            }
            self.primitive.group_drag = Some(v.native(pos, self.grid));
        }
        let Some(anchor) = self.primitive.group_drag else {
            for o in &self.primitive.group {
                paint_annotation(painter, v, o, Color32::YELLOW);
            }
            return false;
        };
        if let Some(pos) = r.interact_pointer_pos() {
            let at = v.native(pos, self.grid);
            let delta = Point::new(at.x - anchor.x, at.y - anchor.y);
            let mut ids = Vec::new();
            for o in members {
                let mut preview = o.clone();
                ids.push(o.id);
                preview.points[0].x += delta.x;
                preview.points[0].y += delta.y;
                paint_annotation(painter, v, &preview, Color32::YELLOW);
            }
            if r.drag_stopped() {
                self.primitive.group_drag = None;
                if delta != Point::default()
                    && self.execute_result(Command::MoveCopperText { ids, delta })
                {
                    self.primitive = Editor::default();
                }
            }
        } else if r.drag_stopped() {
            self.primitive.group_drag = None;
        }
        true
    }
}
