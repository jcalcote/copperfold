use super::*;
use eda_model::primitive::{Face, Kind, Primitive};
use fixed::dimension;

#[derive(Default)]
pub(super) struct Editor {
    pub(super) placing: bool,
    draft: Option<Primitive>,
    original: Option<Primitive>,
    drag: Option<(Point, bool, Option<usize>)>,
}
fn face(l: Layer) -> Face {
    if l == Layer::BottomCopper {
        Face::Bottom
    } else {
        Face::Top
    }
}
fn label(k: Kind) -> &'static str {
    match k {
        Kind::Pad => "Pad",
        Kind::Via => "Via",
    }
}
fn length(ui: &mut egui::Ui, name: &str, v: &mut i64) {
    ui.horizontal(|ui| {
        ui.label(name);
        dimension(ui, v);
    });
}
fn optional(ui: &mut egui::Ui, name: &str, v: &mut Option<i64>) {
    let mut on = v.is_some();
    if ui.checkbox(&mut on, name).changed() {
        *v = on.then_some(0);
    }
    if let Some(n) = v {
        dimension(ui, n);
    }
}
fn fields(ui: &mut egui::Ui, s: &ProjectState, o: &mut Primitive) {
    ui.strong(label(o.kind));
    if o.kind == Kind::Pad {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut o.face, Face::Top, "Top");
            ui.selectable_value(&mut o.face, Face::Bottom, "Bottom");
            ui.selectable_value(&mut o.face, Face::Multi, "Multi-Layer");
        });
        if o.face != Face::Multi {
            o.drill = 0;
        } else if o.drill == 0 {
            o.drill = 314961;
        }
        ui.checkbox(&mut o.rectangular, "Rectangular");
        length(ui, "Height", &mut o.height);
        optional(ui, "Override mask expansion", &mut o.mask_expansion);
        if o.face != Face::Multi {
            optional(ui, "Override paste expansion", &mut o.paste_expansion);
        }
    }
    egui::ComboBox::from_id_salt("primitive-net")
        .selected_text(fixed::label(s, o.net_id))
        .show_ui(ui, |ui| {
            if o.kind != Kind::Via {
                ui.selectable_value(&mut o.net_id, None, "No Net");
            }
            for n in &s.pcb.nets {
                ui.selectable_value(&mut o.net_id, Some(n.id), &n.name);
            }
        });
    length(
        ui,
        if o.kind == Kind::Via {
            "Diameter"
        } else {
            "Width"
        },
        &mut o.width,
    );
    if o.face == Face::Multi {
        length(ui, "Hole Size", &mut o.drill);
        ui.label(format!(
            "Annulus {:.3} mm",
            (if o.kind == Kind::Via {
                o.width
            } else {
                o.width.min(o.height)
            } - o.drill) as f32
                / (2. * NATIVE_PER_MM)
        ));
        ui.checkbox(&mut o.tented[0], "Tent top");
        ui.checkbox(&mut o.tented[1], "Tent bottom");
    }
    ui.checkbox(&mut o.locked, "Locked");
}
fn preview(p: &egui::Painter, v: &View, o: &Primitive) {
    let Some(&a) = o.points.first() else { return };
    let pos = v.screen(a);
    let scale = v.camera.scale / NATIVE_PER_MM;
    let size = Vec2::new(
        o.width as f32,
        if o.kind == Kind::Via {
            o.width
        } else {
            o.height
        } as f32,
    ) * scale;
    p.rect_stroke(
        Rect::from_center_size(pos, size),
        if o.rectangular {
            0
        } else {
            (size.min_elem() / 2.) as u8
        },
        Stroke::new(1.5, Color32::YELLOW),
        egui::StrokeKind::Outside,
    );
    if o.drill > 0 {
        p.circle_stroke(
            pos,
            scale * o.drill as f32 / 2.,
            Stroke::new(1., Color32::YELLOW),
        );
    }
}
fn hit(o: &Primitive, v: &View, pos: Pos2) -> bool {
    let size = Vec2::new(o.width as f32, o.height as f32) * v.camera.scale / NATIVE_PER_MM;
    Rect::from_center_size(v.screen(o.points[0]), size)
        .expand(3.)
        .contains(pos)
}
impl DesktopApp {
    pub(super) fn primitive_menu(&mut self, ui: &mut egui::Ui) {
        for k in [Kind::Pad, Kind::Via] {
            if ui.button(label(k)).clicked() {
                self.start_primitive(k);
                ui.close();
            }
        }
    }
    pub(super) fn start_primitive(&mut self, k: Kind) {
        self.reset_editor_interaction();
        let mut item = Primitive {
            kind: k,
            width: 629921,
            height: 629921,
            face: face(self.layer),
            ..Default::default()
        };
        if k == Kind::Via {
            let Some(s) = &self.state else { return };
            item.face = Face::Multi;
            item.width = 314961;
            item.drill = 118110;
            item.tented = s.pcb.board.via_tenting;
            item.net_id = s
                .pcb
                .nets
                .iter()
                .min_by_key(|n| n.name != "GND")
                .map(|n| n.id);
            if item.net_id.is_none() {
                self.status = "Create a board net before placing a via".into();
                return;
            }
        }
        self.primitive = Editor {
            placing: true,
            draft: Some(item),
            ..Default::default()
        };
        self.reveal(PanelTab::Properties);
        self.status = format!(
            "{} · click to place · Tab for Properties · right-click or Esc to finish",
            label(k)
        );
    }
    pub(super) fn primitive_properties(&mut self, ui: &mut egui::Ui, s: &ProjectState) -> bool {
        let Some(o) = self.primitive.draft.as_mut() else {
            return false;
        };
        if let Some(old) = &self.primitive.original
            && !s.pcb.board.primitives.contains(old)
        {
            self.primitive = Editor::default();
            return false;
        }
        fields(ui, s, o);
        if self.primitive.placing {
            if self.placement_paused && ui.button("Resume placement").clicked() {
                self.placement_paused = false;
            }
            if ui.button("Cancel placement").clicked() {
                self.reset_editor_interaction();
            }
        } else {
            for (i, p) in o.points.iter_mut().enumerate() {
                ui.label(format!("Point {}", i + 1));
                length(ui, "X", &mut p.x);
                length(ui, "Y", &mut p.y);
            }
            let id = o.id;
            let item = o.clone();
            if ui.button("Apply").clicked() {
                self.commit_primitive(Some(id), Some(item));
            }
            if ui.button("Delete").clicked() {
                self.commit_primitive(Some(id), None);
            }
            if ui.button("Cancel").clicked() {
                self.primitive = Editor::default();
            }
        }
        true
    }
    fn commit_primitive(&mut self, object_id: Option<Id>, item: Option<Primitive>) -> bool {
        if item.as_ref().is_some_and(|p| !p.valid()) {
            self.status = "Invalid geometry · check dimensions, hole and layer".into();
            return false;
        }
        if self.execute_result(Command::EditPrimitive { object_id, item }) {
            if !self.primitive.placing {
                self.primitive = Editor::default();
            }
            self.status = if self.primitive.placing {
                "Placed · click again or Esc to finish"
            } else {
                "PCB object updated"
            }
            .into();
            true
        } else {
            false
        }
    }
    pub(super) fn primitive_keys(&mut self, ui: &egui::Ui) -> bool {
        if self.tab != Tab::Pcb || self.primitive.draft.is_none() {
            return false;
        }
        if ui.ctx().text_edit_focused() || egui::Popup::is_any_open(ui.ctx()) {
            return true;
        }
        let key = |k| ui.input(|i| i.key_pressed(k));
        if key(egui::Key::Escape) {
            self.reset_editor_interaction();
            self.status = "Select".into();
            return true;
        }
        if self.primitive.placing {
            if key(egui::Key::Tab) {
                self.placement_paused = !self.placement_paused;
                self.reveal(PanelTab::Properties);
            }
            return true;
        }
        if key(egui::Key::Delete)
            && let Some(p) = &self.primitive.original
        {
            self.commit_primitive(Some(p.id), None);
            return true;
        }
        false
    }
    pub(super) fn primitive_canvas(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        p: &egui::Painter,
        v: &View,
        s: &ProjectState,
    ) -> bool {
        if self.tool != Tool::Select
            || self.dragging
            || self.graphics.busy()
            || self.polygon_active()
            || self.placing_fixed()
        {
            return false;
        }
        let cursor = r.hover_pos().map(|q| v.native(q, self.grid));
        if self.primitive.placing {
            if self.placement_paused {
                return true;
            }
            if r.secondary_clicked() {
                self.reset_editor_interaction();
                self.status = "Select".into();
                return true;
            }
            if let Some(at) = cursor {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                let mut item = self.primitive.draft.clone().unwrap();
                item.points.push(at);
                preview(p, v, &item);
                if r.clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Enter))
                        && !ui.ctx().text_edit_focused()
                {
                    self.commit_primitive(None, Some(item));
                }
            }
            return true;
        }
        if let Some(ref o) = self.primitive.original {
            if !s.pcb.board.primitives.contains(o) {
                self.primitive = Editor::default();
            } else {
                preview(p, v, o);
            }
        }
        let drag = r.drag_started_by(egui::PointerButton::Primary);
        if drag || r.clicked() {
            let pos = if drag {
                ui.input(|i| i.pointer.press_origin())
            } else {
                r.hover_pos()
            };
            self.primitive = Editor::default();
            if let Some(pos) = pos
                && let Some(o) = s.pcb.board.primitives.iter().rev().find(|o| {
                    (o.face == Face::Multi || o.face == face(self.layer)) && hit(o, v, pos)
                })
            {
                self.selection.replace(None);
                self.fixed = Default::default();
                self.graphics = Default::default();
                self.primitive.original = Some(o.clone());
                self.primitive.draft = Some(o.clone());
                self.reveal(PanelTab::Properties);
                if drag && !o.locked {
                    self.primitive.drag = Some((
                        v.native(pos, self.grid),
                        ui.input(|i| i.modifiers.ctrl),
                        None,
                    ));
                }
                self.status = "Drag to move · Ctrl+drag to copy · Delete to remove".into();
                return true;
            }
        }
        if let Some((anchor, copy, handle)) = self.primitive.drag {
            let mut o = self.primitive.original.clone().unwrap();
            if let Some(at) = r.interact_pointer_pos().map(|pos| v.native(pos, self.grid)) {
                for (i, q) in o.points.iter_mut().enumerate() {
                    if handle.is_none_or(|j| j == i) {
                        q.x += at.x - anchor.x;
                        q.y += at.y - anchor.y;
                    }
                }
                preview(p, v, &o);
                if r.drag_stopped() {
                    self.primitive.drag = None;
                    self.commit_primitive((!copy).then_some(o.id), Some(o));
                }
            } else if r.drag_stopped() {
                self.primitive.drag = None
            }
            return true;
        }
        false
    }
}
