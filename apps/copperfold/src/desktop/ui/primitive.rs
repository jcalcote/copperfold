use super::*;
use eda_model::primitive::{Face, Kind, Primitive};
use fixed::dimension;

#[derive(Default)]
pub(super) struct Editor {
    pub(super) placing: bool,
    unplated: bool,
    draft: Option<Primitive>,
    original: Option<Primitive>,
    drag: Option<(Point, bool, Option<usize>)>,
}
impl Editor {
    pub(super) fn pending_edit(&self) -> bool {
        self.placing || self.drag.is_some() || self.draft != self.original
    }
}
impl Editor {
    pub(super) fn selected_arc(&self) -> Option<Id> {
        self.original
            .as_ref()
            .filter(|o| o.routed && self.drag.is_none())
            .map(|o| o.id)
    }
}
fn face(l: Layer) -> Face {
    if let Layer::Inner(n) = l {
        Face::Inner(n)
    } else if l == Layer::BottomCopper {
        Face::Bottom
    } else {
        Face::Top
    }
}
fn label(k: Kind) -> &'static str {
    match k {
        Kind::Pad => "Pad",
        Kind::Cutout => "Define Board Cutout",
        Kind::Slot => "Routed Slot",
        Kind::Mask => "Solder Mask Opening",
        Kind::Paste => "Paste Mask Opening",
        Kind::Dimension => "Linear Dimension",
        Kind::Text => "String",
        Kind::Via => "Via",
        Kind::KeepoutArc => "Arc",
        Kind::KeepoutTrack => "Track",
        Kind::KeepoutFill => "Fill",
        Kind::KeepoutRegion => "Region",
        Kind::Line => "Line",
        Kind::Arc => "Arc (Center)",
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
    if o.keepout() || o.stroke() || o.kind == Kind::Pad {
        ui.horizontal_wrapped(|ui| {
            for l in s.pcb.board.layers().into_iter().filter(|l| l.bit() > 2) {
                ui.selectable_value(&mut o.face, face(l), s.pcb.board.title(l));
            }
        });
    }
    ui.strong(label(o.kind));
    if o.kind == Kind::Via {
        egui::ComboBox::from_id_salt("manual-span")
            .selected_text(o.span.map_or("Through".into(), |[a, b]| {
                format!("{} to {}", s.pcb.board.title(a), s.pcb.board.title(b))
            }))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut o.span, None, "Through");
                for r in &s.pcb.board.stack {
                    for v in &r.via_types {
                        ui.selectable_value(
                            &mut o.span,
                            Some([r.layer, v.end]),
                            format!("{} to {}", r.name, s.pcb.board.title(v.end)),
                        );
                    }
                }
            });
    }
    if o.annotation() || o.aperture() {
        if o.kind == Kind::Text {
            ui.text_edit_singleline(&mut o.text);
            ui.horizontal_wrapped(|ui| {
                for (side, name) in [
                    (Face::TopOverlay, "Top Overlay"),
                    (Face::BottomOverlay, "Bottom Overlay"),
                    (Face::Mechanical, "Mechanical 1"),
                ] {
                    if ui.selectable_value(&mut o.face, side, name).changed() {
                        o.mirror_x = side == Face::BottomOverlay;
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut o.mirror_x, "Mirror X");
                ui.checkbox(&mut o.mirror_y, "Mirror Y");
            });
            if ui.button(format!("Rotate · {}°", o.rotation)).clicked() {
                o.rotation = (o.rotation + 90) % 360;
            }
            ui.small("A–Z, numbers, space and + - * / . _ ?");
        } else if o.aperture() {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut o.face, Face::Top, "Top");
                ui.selectable_value(&mut o.face, Face::Bottom, "Bottom");
            });
            ui.checkbox(&mut o.rectangular, "Rectangular");
        } else {
            ui.label("Mechanical 1 · aligned distance in mm");
        }
        length(ui, "Height", &mut o.height);
        length(
            ui,
            if o.aperture() { "Width" } else { "Stroke" },
            &mut o.width,
        );
        ui.checkbox(&mut o.locked, "Locked");
        return;
    }
    if o.cut() {
        if o.kind == Kind::Slot {
            length(ui, "Slot width", &mut o.width);
        }
        ui.label("Through board · non-plated profile");
        ui.checkbox(&mut o.locked, "Locked");
        return;
    }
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
        if o.face == Face::Multi && !o.rectangular && o.width == o.height {
            ui.collapsing("Pad stack · diameters in µm", |ui| {
                for r in s.pcb.board.stackup() {
                    ui.horizontal(|ui| {
                        let mut over = o.lands_um.iter().any(|(l, _)| *l == r.layer);
                        if ui.checkbox(&mut over, &r.name).changed() {
                            if over {
                                o.lands_um
                                    .push((r.layer, (o.width as f64 * 0.00254).round() as u32))
                            } else {
                                o.lands_um.retain(|(l, _)| *l != r.layer)
                            }
                        }
                        if let Some((_, d)) = o.lands_um.iter_mut().find(|(l, _)| *l == r.layer) {
                            ui.add(egui::DragValue::new(d).range(1..=50000));
                        }
                    });
                }
            });
        } else if !o.lands_um.is_empty() {
            ui.label("Layer overrides require a round multi-layer pad.");
            if ui.button("Clear land overrides").clicked() {
                o.lands_um.clear()
            }
        }
        optional(ui, "Override mask expansion", &mut o.mask_expansion);
        if o.face != Face::Multi {
            optional(ui, "Override paste expansion", &mut o.paste_expansion);
        }
    }
    if o.keepout() {
        ui.label("Restricted for Layer");
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut o.face, Face::Multi, "All");
            ui.selectable_value(&mut o.face, Face::Top, "Top");
            ui.selectable_value(&mut o.face, Face::Bottom, "Bottom");
        });
        ui.strong("Keepout Restrictions");
        for (flag, label) in o.restrictions.iter_mut().zip([
            "Tracks",
            "Vias",
            "SMD pads",
            "Through-hole pads",
            "Copper areas",
        ]) {
            ui.checkbox(flag, label);
        }
        if o.arc() {
            ui.checkbox(&mut o.clockwise, "Clockwise");
        }
        if !o.region() {
            length(ui, "Width", &mut o.width);
        }
        ui.checkbox(&mut o.locked, "Locked");
        return;
    }
    if o.stroke() {
        ui.horizontal_wrapped(|ui| {
            for (f, l) in [
                (Face::Top, "Top Layer"),
                (Face::Bottom, "Bottom Layer"),
                (Face::TopOverlay, "Top Overlay"),
                (Face::BottomOverlay, "Bottom Overlay"),
                (Face::Mechanical, "Mechanical 1"),
            ] {
                ui.selectable_value(&mut o.face, f, l);
            }
        });
        if o.arc() {
            ui.checkbox(&mut o.clockwise, "Clockwise");
        }
    }
    if o.layers() == 0 {
        o.net_id = None;
    } else {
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
    }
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
    if o.annotation() {
        paint_annotation(p, v, o, Color32::YELLOW);
        for q in &o.points {
            p.circle_filled(v.screen(*q), 3., Color32::YELLOW);
        }
        return;
    }
    if o.stroke() || o.keepout() || o.cut() {
        paint(p, v, o, Color32::YELLOW);
        for pt in &o.points {
            p.circle_filled(v.screen(*pt), 3., Color32::YELLOW);
        }
        return;
    }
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
fn paint(p: &egui::Painter, v: &View, o: &Primitive, color: Color32) {
    let mut pts = o.path().iter().map(|pt| v.screen(*pt)).collect::<Vec<_>>();
    if o.region() && pts.len() >= 3 {
        if eda_engine::board_shape::valid_outline(&o.path()) {
            p.add(egui::Shape::mesh(board_fill(
                &pts,
                color.gamma_multiply(0.22),
            )));
        }
        pts.push(pts[0]);
    }
    if pts.len() > 1 {
        p.add(egui::Shape::line(
            pts,
            Stroke::new(
                if o.region() {
                    1.5
                } else {
                    (o.width as f32 / NATIVE_PER_MM * v.camera.scale).max(1.)
                },
                color,
            ),
        ));
    }
}
fn hit(o: &Primitive, v: &View, pos: Pos2) -> bool {
    if o.annotation() {
        return eda_engine::legend::marks(o).into_iter().any(|l| {
            segment_distance([screen_pt(v, l.from), screen_pt(v, l.to)], pos)
                < 4. + l.width as f32 / NATIVE_PER_MM * v.camera.scale / 2.
        });
    }
    if o.stroke() || o.keepout() || o.cut() {
        if o.region() {
            let path = o.path();
            if eda_engine::geometry::inside_polygon(
                v.native(pos, 0.).into(),
                &path.iter().copied().map(Into::into).collect::<Vec<_>>(),
            ) {
                return true;
            }
        }
        return o.path().windows(2).any(|w| {
            segment_distance([v.screen(w[0]), v.screen(w[1])], pos)
                < 4. + o.width as f32 / NATIVE_PER_MM * v.camera.scale / 2.
        });
    }
    let size = Vec2::new(o.width as f32, o.height as f32) * v.camera.scale / NATIVE_PER_MM;
    Rect::from_center_size(v.screen(o.points[0]), size)
        .expand(3.)
        .contains(pos)
}
fn screen_pt(v: &View, q: eda_engine::geometry::P) -> Pos2 {
    v.screen(Point::new(q.x.round() as i64, q.y.round() as i64))
}
fn paint_annotation(p: &egui::Painter, v: &View, o: &Primitive, color: Color32) {
    for l in eda_engine::legend::marks(o) {
        draw_track_segment(
            p,
            [screen_pt(v, l.from), screen_pt(v, l.to)],
            (l.width as f32 / NATIVE_PER_MM * v.camera.scale).max(1.),
            color,
        );
    }
}
pub(super) fn drawings(p: &egui::Painter, s: &ProjectState, v: &View) {
    for o in s
        .pcb
        .board
        .primitives
        .iter()
        .filter(|o| o.layers() == 0 && !o.cut())
    {
        let color = match o.face {
            Face::Mechanical => Color32::from_rgb(210, 130, 255),
            Face::BottomOverlay => Color32::LIGHT_BLUE,
            _ => Color32::LIGHT_YELLOW,
        };
        if o.annotation() {
            paint_annotation(p, v, o, color);
        } else if o.stroke() {
            paint(p, v, o, color);
        }
    }
}
pub(super) fn draw(p: &egui::Painter, s: &ProjectState, v: &View, options: PcbViewOptions) {
    for o in s
        .pcb
        .board
        .primitives
        .iter()
        .filter(|o| o.stroke() || o.keepout() || o.cut())
    {
        if o.cut() {
            let pts = o
                .path()
                .into_iter()
                .map(|q| v.screen(q))
                .collect::<Vec<_>>();
            p.add(egui::Shape::mesh(board_fill(&pts, Color32::from_gray(208))));
            p.add(egui::Shape::closed_line(
                pts,
                Stroke::new(1.5, Color32::WHITE),
            ));
            continue;
        }
        if o.keepout() {
            if o.layers() & options.inner != 0
                || o.face == Face::Multi
                || (options.top && o.face == Face::Top)
                || (options.bottom && o.face == Face::Bottom)
            {
                paint(p, v, o, Color32::from_rgb(245, 90, 215));
            }
            continue;
        }
        let color = match o.face {
            Face::Inner(n) if options.inner & o.layers() != 0 => {
                options.net_color(Layer::Inner(n), o.net_id)
            }
            Face::Top if options.top => options.net_color(Layer::TopCopper, o.net_id),
            Face::Bottom if options.bottom => options.net_color(Layer::BottomCopper, o.net_id),

            _ => continue,
        };
        paint(p, v, o, color);
    }
}
impl DesktopApp {
    pub(super) fn cutout_menu(&mut self, ui: &mut egui::Ui) {
        for k in [Kind::Cutout, Kind::Slot] {
            if ui.button(label(k)).clicked() {
                self.start_primitive(k);
                ui.close();
            }
        }
    }
    pub(super) fn primitive_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Keepout", |ui| {
            for k in [
                Kind::KeepoutTrack,
                Kind::KeepoutArc,
                Kind::KeepoutFill,
                Kind::KeepoutRegion,
            ] {
                if ui.button(label(k)).clicked() {
                    self.start_primitive(k);
                    ui.close();
                }
            }
        });
        for k in [
            Kind::Pad,
            Kind::Via,
            Kind::Line,
            Kind::Arc,
            Kind::Text,
            Kind::Dimension,
            Kind::Mask,
            Kind::Paste,
        ] {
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
        if item.aperture() {
            item.rectangular = true;
            let side = usize::from(item.face == Face::Bottom);
            if k == Kind::Mask {
                self.mask_visible[side] = true;
            } else {
                self.paste_visible[side] = true;
            }
        }
        if item.annotation() {
            item.width = 59055;
            item.height = 393701;
            item.face = if k == Kind::Dimension {
                Face::Mechanical
            } else if self.layer == Layer::TopCopper {
                Face::TopOverlay
            } else {
                Face::BottomOverlay
            };
            item.mirror_x = item.face == Face::BottomOverlay;
            item.text = "TEXT".into();
        }
        if item.cut() {
            item.face = Face::Mechanical;
            item.width = 393701;
        }
        if item.keepout() {
            item.restrictions = [true; 5];
            item.face = Face::Multi;
        }
        if item.stroke() || item.keepout() {
            item.width = 118110;
        }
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
        if self.primitive.placing && o.kind == Kind::Pad {
            if o.face == Face::Multi && !o.rectangular {
                let mut plated = !self.primitive.unplated;
                if ui.checkbox(&mut plated, "Plated").changed() {
                    self.primitive.unplated = !plated;
                }
            } else {
                self.primitive.unplated = false;
            }
        }
        if self.primitive.unplated {
            ui.strong("Multi-Layer · Round · Nonplated");
            ui.label("Mounting hole only · no copper or pin");
            length(ui, "Hole Size", &mut o.drill);
            ui.checkbox(&mut o.tented[0], "Tent top");
            ui.checkbox(&mut o.tented[1], "Tent bottom");
        } else {
            fields(ui, s, o);
        }
        if o.aperture() {
            let side = usize::from(o.face == Face::Bottom);
            if o.kind == Kind::Mask {
                self.mask_visible[side] = true;
            } else {
                self.paste_visible[side] = true;
            }
        }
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
        if let Some(o) = &item
            && !o.valid()
        {
            if o.keepout() && !o.restrictions.contains(&true) {
                self.status = "Select at least one keepout restriction".into();
                return false;
            }
            if o.kind == Kind::Text {
                self.status =
                    "Check text characters and make height larger than stroke width".into();
                return false;
            }
            if o.region() {
                self.status="Invalid profile · avoid crossings and repeats · Backspace removes the last point".into();
                return false;
            }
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
            if key(egui::Key::Backspace) {
                self.primitive.draft.as_mut().unwrap().points.pop();
            }
            if let Some(o) = self.primitive.draft.as_mut()
                && o.kind == Kind::Text
            {
                if key(egui::Key::X) {
                    o.mirror_x = !o.mirror_x;
                }
                if key(egui::Key::Y) {
                    o.mirror_y = !o.mirror_y;
                }
                if key(egui::Key::Space) {
                    o.rotation = (o.rotation
                        + if ui.input(|i| i.modifiers.shift) {
                            270
                        } else {
                            90
                        })
                        % 360;
                }
            }
            if key(egui::Key::Space) {
                let o = self.primitive.draft.as_mut().unwrap();
                if o.arc() {
                    o.clockwise = !o.clockwise;
                } else if o.kind == Kind::Pad || o.aperture() {
                    std::mem::swap(&mut o.width, &mut o.height);
                }
            }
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
                let o = self.primitive.draft.clone().unwrap();
                if o.polygon() && o.points.len() >= 3 && !self.commit_primitive(None, Some(o)) {
                    return true;
                }
                self.reset_editor_interaction();
                self.status = "Select".into();
                return true;
            }
            if let Some(at) = cursor {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                let mut item = self.primitive.draft.clone().unwrap();
                item.points.push(at);
                if self.primitive.unplated {
                    p.circle_stroke(
                        v.screen(at),
                        item.drill as f32 * v.camera.scale / NATIVE_PER_MM / 2.,
                        Stroke::new(2., Color32::LIGHT_BLUE),
                    );
                    if r.clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Enter))
                            && !ui.ctx().text_edit_focused()
                    {
                        self.execute(Command::SetMountingHole {
                            hole_id: None,
                            position: coordinate(at),
                            diameter: selection::width_mm(item.drill),
                            unit: Unit::Millimeter,
                            mask_open: Some(item.tented.map(|x| !x)),
                        });
                    }
                    return true;
                }
                preview(p, v, &item);
                if r.clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Enter))
                        && !ui.ctx().text_edit_focused()
                {
                    if item.polygon() && item.points.len() >= 4 && item.points[0] == at {
                        item.points.pop();
                        if self.commit_primitive(None, Some(item)) {
                            self.reset_editor_interaction();
                        }
                        return true;
                    }
                    if item.points.len() < item.anchors() {
                        self.status = match (item.kind, item.points.len()) {
                            (Kind::Dimension, 1) => "Choose second reference",
                            (Kind::Dimension, 2) => "Set dimension line offset",
                            (Kind::Arc, 1) => "Set radius",
                            (Kind::Arc, 2) => "Set start angle",
                            (Kind::Arc, 3) => "Set end angle · Space reverses direction",
                            _ => "Click endpoint",
                        }
                        .into();
                        self.primitive.draft = Some(item);
                    } else {
                        let chain = matches!(item.kind, Kind::Line | Kind::KeepoutTrack);
                        if self.commit_primitive(None, Some(item)) {
                            self.primitive.draft.as_mut().unwrap().points =
                                if chain { vec![at] } else { vec![] };
                        }
                    }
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
            let visible = |o: &Primitive| {
                let side = usize::from(o.face == Face::Bottom);
                match o.kind {
                    Kind::Mask => self.mask_visible[side],
                    Kind::Paste => self.paste_visible[side],
                    _ => {
                        o.layers() == 0
                            || o.face == Face::Multi
                            || (o.face == face(self.layer) && self.pick_layer(self.layer))
                    }
                }
            };
            let handle = pos.and_then(|q| {
                self.primitive.original.as_ref().and_then(|o| {
                    (o.stroke() || o.keepout() || o.cut() || o.annotation())
                        .then(|| {
                            o.points
                                .iter()
                                .position(|pt| q.distance(v.screen(*pt)) < 6.)
                                .map(|i| (o.id, i))
                        })
                        .flatten()
                })
            });
            let picked = pos.and_then(|q| {
                s.pcb
                    .board
                    .primitives
                    .iter()
                    .find(|o| handle.is_some_and(|h| h.0 == o.id))
                    .or_else(|| {
                        s.pcb.board.primitives.iter().rev().find(|o| {
                            self.allows(o.id)
                                && self.pcb_ui.filter.primitive(o.kind)
                                && visible(o)
                                && hit(o, v, q)
                        })
                    })
            });
            self.primitive = Editor::default();
            if let Some(pos) = pos
                && let Some(o) = picked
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
                        handle.filter(|h| h.0 == o.id).map(|h| h.1),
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
pub(super) fn segment_distance([a, b]: [Pos2; 2], pos: Pos2) -> f32 {
    let d = b - a;
    pos.distance(a + d * ((pos - a).dot(d) / d.length_sq().max(f32::EPSILON)).clamp(0., 1.))
}

impl SelectionFilter {
    pub(super) fn primitive(self, kind: Kind) -> bool {
        match kind {
            Kind::Pad => self.pads,
            Kind::Via => self.vias,
            Kind::Arc | Kind::Line | Kind::KeepoutTrack | Kind::KeepoutArc => self.tracks,
            Kind::KeepoutFill | Kind::KeepoutRegion => self.fixed,
            _ => true,
        }
    }
}
