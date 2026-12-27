use super::*;
use eda_model::marks::{Film, Form, Mark};
use eda_model::primitive::{Face, Kind, Primitive};
use fixed::dimension;
mod artwork;
mod border;
pub(super) mod captions;
mod placement;
use placement::ArcMode;

#[derive(Default)]
pub(super) struct Editor {
    pub(super) placing: bool,
    dimension_cursor: Option<Point>,
    dimension_fit: Option<(Id, Rect)>,
    show_review: bool,
    editing_owner: Option<Id>,
    group: Vec<Primitive>,
    group_drag: Option<Point>,
    unplated: bool,
    auto: bool,
    assigning: bool,
    pub(super) detached: bool,
    arc_mode: ArcMode,
    mode: usize,
    forward: bool,
    single: bool,
    radius: i64,
    steps: Vec<(Point, Option<Id>, Option<ProjectRevision>)>,
    previous: Option<Id>,
    vertex: Option<usize>,
    split: bool,
    anchor: Option<Point>,
    flip_x: bool,
    flip_y: bool,
    turns: u16,
    picker: bool,
    first: Option<Point>,
    fill: bool,
    border: Option<Vec<Point>>,
    corner: usize,

    parameters: Option<(
        eda_model::captions::Parameters,
        eda_model::captions::Parameters,
    )>,
    new_parameter: (String, String),
    draft: Option<Primitive>,
    pub(super) original: Option<Primitive>,
    drag: Option<(Point, bool, Option<usize>)>,
}
impl Editor {
    fn dimension_preview(&self) -> Option<Primitive> {
        let mut o = self
            .draft
            .as_ref()
            .filter(|o| o.kind == Kind::Dimension)?
            .clone();
        if self.placing {
            o.points.push(self.dimension_cursor?);
        }
        Some(o)
    }
    // Adjust the camera only on selection, pause or a changed panel boundary.
    // A manual pan or an in-progress drag must keep its native pointer mapping.
    pub(super) fn reveal_dimension(&mut self, v: &mut View, canvas: Rect, paused: bool) {
        if self.placing && !paused {
            self.dimension_fit = None;
            return;
        }
        if self.drag.is_some() || self.detached || canvas.width() < 50. || canvas.height() < 80. {
            return;
        }
        let Some(o) = self.dimension_preview() else {
            return;
        };
        if self.dimension_fit == Some((o.id, canvas)) {
            return;
        }
        self.dimension_fit = Some((o.id, canvas));
        let mut safe = canvas.shrink(16.);
        if paused {
            safe.min.y += 30.;
        }
        let mut bounds = Rect::NOTHING;
        for pt in handles(&o) {
            bounds.extend_with(v.screen(pt));
        }
        if !bounds.is_finite() || safe.contains_rect(bounds) {
            return;
        }
        let factor = (safe.width() / bounds.width().max(1.))
            .min(safe.height() / bounds.height().max(1.))
            .min(1.);
        v.camera.zoom_at(v.rect, bounds.center(), factor);
        v.camera.pan(safe.center() - bounds.center());
    }
    pub(super) fn cancel_drag(&mut self) {
        self.drag = None;
        self.group_drag = None;
    }
    pub(super) fn panning(&self) -> bool {
        self.placing || self.drag.is_some() || self.group_drag.is_some()
    }
    pub(super) fn drawing(&mut self, id: Id) {
        if self.placing
            && let Some(o) = &mut self.draft
            && (o.stroke() || o.annotation())
        {
            o.face = Face::Drawing(id);
            o.caption = None;
            o.net_id = None;
            o.mask_expansion = None;
        }
    }
    pub(super) fn set_layer(&mut self, layer: Layer) {
        if self.placing
            && let Some(p) = &mut self.draft
            && (p.keepout() || p.stroke() || p.kind == Kind::Pad || p.caption.is_some())
        {
            if p.caption.is_some()
                && matches!(p.face, Face::Bottom | Face::BottomOverlay)
                    != (layer == Layer::BottomCopper)
            {
                p.mirror_x ^= true;
            }
            p.face = face(layer);
        }
    }
    pub(super) fn pending_edit(&self) -> bool {
        self.placing
            || self.drag.is_some()
            || self.group_drag.is_some()
            || self.draft != self.original
    }
}
impl Editor {
    pub(super) fn route_object(&self) -> Option<Id> {
        self.original
            .as_ref()
            .filter(|o| (o.routed || o.land()) && !self.pending_edit())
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
pub(super) fn guarded_kind(k: Kind) -> &'static str {
    match k {
        Kind::Cutout => "Cutout",
        Kind::Slot => "Slot",
        Kind::Mask => "Mask",
        Kind::Paste => "Paste",
        Kind::Dimension => "Dimension",
        Kind::Arc | Kind::KeepoutArc => "Arc",
        Kind::KeepoutRegion => "Region",
        Kind::Line => "Track",
        _ => label(k),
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
        Kind::KeepoutArc => "Arc (Center)",
        Kind::KeepoutTrack => "Track",
        Kind::KeepoutFill => "Fill",
        Kind::KeepoutRegion => "Solid Region",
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
fn fields(ui: &mut egui::Ui, s: &ProjectState, o: &mut Primitive, mut auto: Option<&mut bool>) {
    if o.keepout() || o.stroke() && o.ink.curve.is_none() || o.kind == Kind::Pad {
        ui.horizontal_wrapped(|ui| {
            for l in s
                .pcb
                .board
                .layers()
                .into_iter()
                .filter(|l| l.bit() > 2 && s.pcb.board.signal(*l))
            {
                ui.selectable_value(&mut o.face, face(l), s.pcb.board.title(l));
            }
        });
    }
    if let Some(m) = &o.mark {
        ui.strong(if m.target() {
            "Alignment Target".into()
        } else {
            format!("{:?} Dimension", m.form)
        });
    } else if let Some(curve) = o.ink.curve {
        ui.strong(format!("{curve:?}"));
    } else if o.kind != Kind::Text {
        ui.strong(label(o.kind));
    }
    if o.caption.is_none()
        && (o.stroke() || o.annotation())
        && (o.layers() == 0 || o.stroke())
        && !s.pcb.board.drawings.layers.is_empty()
    {
        let layers = || {
            s.pcb.board.drawings.layers.iter().flat_map(|m| {
                m.sides()
                    .map(|(id, l)| (Face::Drawing(id), format!("{} · {}", m.label(id), l.number)))
            })
        };
        egui::ComboBox::from_id_salt("drawing layer")
            .selected_text(
                layers()
                    .find(|(f, _)| *f == o.face)
                    .map(|(_, n)| n)
                    .unwrap_or_else(|| "Mechanical Layers".into()),
            )
            .show_ui(ui, |ui| {
                for (face, name) in layers() {
                    if ui.selectable_value(&mut o.face, face, name).changed() {
                        o.net_id = None;
                        o.mask_expansion = None;
                    }
                }
            });
        if matches!(o.face, Face::Drawing(_)) {
            if o.stroke() {
                egui::ComboBox::from_label("Line style")
                    .selected_text(if o.ink.pattern.is_empty() {
                        "solid"
                    } else {
                        &o.ink.pattern
                    })
                    .show_ui(ui, |ui| {
                        for pattern in ["", "dash", "dot", "dash_dot", "dash_dot_dot"] {
                            ui.selectable_value(
                                &mut o.ink.pattern,
                                pattern.to_owned(),
                                if pattern.is_empty() { "solid" } else { pattern },
                            );
                        }
                    });
                if o.points.len() > 2 || o.ink.curve.is_some() {
                    ui.checkbox(&mut o.ink.fill, "Filled");
                }
                if o.ink.curve.is_some() {
                    length(ui, "Width", &mut o.width);
                    ui.checkbox(&mut o.locked, "Locked");
                    return;
                }
            } else if o.kind == Kind::Text {
                ui.text_edit_multiline(&mut o.text);
                ui.checkbox(&mut o.ink.hidden, "Hidden");
                ui.checkbox(&mut o.mirror_x, "Mirror X");
                ui.checkbox(&mut o.mirror_y, "Mirror Y");
                ui.add(
                    egui::DragValue::new(&mut o.rotation)
                        .range(0..=359)
                        .suffix("°"),
                );
                length(ui, "Height", &mut o.height);
                length(ui, "Character width", &mut o.ink.font_width);
                length(ui, "Stroke", &mut o.width);
                ui.checkbox(&mut o.locked, "Locked");
                return;
            }
        }
    }
    if o.kind == Kind::Via {
        egui::ComboBox::from_id_salt("manual-span")
            .selected_text(o.span.map_or_else(
                || s.pcb.board.via_name(3),
                |[a, b]| {
                    s.pcb
                        .board
                        .span(a, b)
                        .map_or_else(|| "Missing span".into(), |m| s.pcb.board.via_name(m))
                },
            ))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut o.span, None, s.pcb.board.via_name(3));
                for r in &s.pcb.board.stack {
                    for v in &r.via_types {
                        let Some(mask) = s.pcb.board.span(r.layer, v.end) else {
                            continue;
                        };
                        if mask == 3 {
                            continue;
                        }
                        ui.selectable_value(
                            &mut o.span,
                            Some([r.layer, v.end]),
                            s.pcb.board.via_name(mask),
                        );
                    }
                }
            });
    }
    if o.annotation() || o.aperture() {
        if o.kind == Kind::Text {
            captions::fields(ui, s, o);
            ui.horizontal_wrapped(|ui| {
                for l in s
                    .pcb
                    .board
                    .layers()
                    .into_iter()
                    .filter(|l| s.pcb.board.signal(*l))
                {
                    if ui
                        .selectable_value(&mut o.face, face(l), s.pcb.board.title(l))
                        .changed()
                    {
                        o.mirror_x = l == Layer::BottomCopper;
                    }
                }
            });
            let mut custom = o.text_width != 0;
            if ui.checkbox(&mut custom, "Custom text width").changed() {
                o.text_width = if custom { o.height.max(o.width + 1) } else { 0 }
            }
            if custom {
                length(ui, "Text width", &mut o.text_width)
            }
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
            ui.horizontal_wrapped(|ui| {
                if ui.button("Rotate").clicked() {
                    o.rotation = (o.rotation + 90) % 360;
                }
                if o.caption.is_none() {
                    ui.add(
                        egui::DragValue::new(&mut o.rotation)
                            .range(0..=359)
                            .suffix("°"),
                    );
                    return;
                }
                let mut angle = o.text_angle();
                if ui
                    .add(
                        egui::DragValue::new(&mut angle)
                            .range(-360.0..=360.0)
                            .max_decimals(6)
                            .suffix("°"),
                    )
                    .changed()
                    && angle.is_finite()
                {
                    o.set_text_angle(angle);
                }
            });
        } else if o.aperture() {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut o.face, Face::Top, "Top");
                ui.selectable_value(&mut o.face, Face::Bottom, "Bottom");
            });
            ui.checkbox(&mut o.rectangular, "Rectangular");
            if ui.button(format!("Rotate · {}°", o.rotation)).clicked() {
                o.rotation = (o.rotation + 90) % 360
            }
        } else {
            artwork::settings(ui, o);
        }
        length(
            ui,
            if o.mark.as_ref().is_some_and(|m| m.target()) {
                "Size"
            } else {
                "Height"
            },
            &mut o.height,
        );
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
            if ui.button("Reverse").clicked() {
                o.points.reverse()
            }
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
        if ui.button(format!("Rotate · {}°", o.rotation)).clicked() {
            o.rotation = (o.rotation + 90) % 360
        }
        if o.face != Face::Multi {
            ui.checkbox(
                &mut o.tented[usize::from(o.face == Face::Bottom)],
                "Tent mask",
            );
        }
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
    if o.stroke() && matches!(o.face, Face::Top | Face::Bottom) {
        optional(ui, "Solder mask opening", &mut o.mask_expansion);
    }
    if o.layers() == 0 {
        o.net_id = None;
    } else {
        let automatic = auto.as_deref().copied().unwrap_or(false);
        egui::ComboBox::from_id_salt("primitive-net")
            .selected_text(if automatic {
                "Auto · adopt on contact"
            } else {
                fixed::label(s, o.net_id)
            })
            .show_ui(ui, |ui| {
                if let Some(a) = auto.as_deref_mut()
                    && ui
                        .selectable_label(automatic, "Auto · adopt on contact")
                        .clicked()
                {
                    *a = true;
                    o.net_id = None
                }
                for net in std::iter::once(None).chain(s.pcb.nets.iter().map(|n| Some(n.id))) {
                    if ui
                        .selectable_label(!automatic && net == o.net_id, fixed::label(s, net))
                        .clicked()
                    {
                        if let Some(a) = auto.as_deref_mut() {
                            *a = false
                        }
                        o.net_id = net;
                    }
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
// V05 fill handles are ordered as four corners, four edge midpoints,
// and a rotation knob held off the first edge in screen coordinates.
const ROTATE_FILL: usize = 8;
fn rotation_knob(o: &Primitive, v: &View) -> Option<(Pos2, Pos2)> {
    if o.caption.is_some()
        && !o.hidden_text()
        && let Some(&a) = o.points.first()
    {
        let corner = v.screen(handles(o)[1]);
        let dir = (corner - v.screen(a)).normalized();
        return Some((corner, corner + dir * 23.));
    }
    if o.kind != Kind::KeepoutFill {
        return None;
    }
    let pts = o.path();
    if pts.len() != 4 {
        return None;
    }
    let center = v.screen(fixed::transform::Dimensions::read(&pts).center);
    let side = v.screen(pts[0]).lerp(v.screen(pts[1]), 0.5);
    Some((side, side + (side - center).normalized() * 24.))
}
fn handles(o: &Primitive) -> Vec<Point> {
    if !o.points.is_empty() && (o.kind == Kind::Text || o.aperture()) {
        return artwork::size_handles(o);
    }
    if let Some(m) = &o.mark
        && o.points.len() == o.anchors()
    {
        let mut pts = o.points.clone();
        if eda_engine::legend::marks::inside_radial(o) {
            return vec![o.points[1], o.text_position.unwrap()];
        }
        if m.form == Form::Radial {
            pts.extend(eda_engine::legend::marks::elbow(o));
        }
        if matches!(m.form, Form::Linear | Form::Radial) {
            pts.extend(eda_engine::legend::marks::text_anchor(o));
        }
        if m.form == Form::Linear
            && let Some([a, b]) = eda_engine::legend::marks::linear_handles(o)
        {
            pts[2] = a;
            pts.push(b);
        }
        return pts;
    }
    if o.kind == Kind::Dimension && o.points.len() == 3 {
        let mut pts = o.points.clone();
        pts.push(artwork::text_handle(o));
        if let Some([a, b]) = eda_engine::legend::marks::linear_handles(o) {
            pts[2] = a;
            pts.push(b)
        }
        return pts;
    }
    if matches!(
        o.kind,
        Kind::KeepoutRegion | Kind::KeepoutFill | Kind::Cutout
    ) {
        let mut v = if o.kind == Kind::Cutout {
            o.points.clone()
        } else {
            o.path()
        };
        let n = v.len();
        for i in 0..n {
            let a = v[i];
            let b = v[(i + 1) % n];
            v.push(Point::new((a.x + b.x) / 2, (a.y + b.y) / 2))
        }
        return v;
    }
    if let Some((c, r, a, s)) = o.arc_geometry()
        && o.points.len() == 4
    {
        let ray = |d: f64| {
            Point::new(
                c.x + (r * d.cos()).round() as i64,
                c.y + (r * d.sin()).round() as i64,
            )
        };
        return vec![c, ray(a + s / 2.), ray(a), ray(a + s)];
    }
    o.points.clone()
}
impl Editor {
    fn transform(&self, o: &mut Primitive, anchor: Point, at: Point, handle: Option<usize>) {
        if let Some(i) = handle {
            if i == ROTATE_FILL && o.caption.is_some() {
                let center = o.points[0];
                let angle = |q: Point| ((q.y - center.y) as f64).atan2((q.x - center.x) as f64);
                if center != at && center != anchor {
                    let turns =
                        ((angle(at) - angle(anchor)) / std::f64::consts::FRAC_PI_2).round() as i32;
                    o.rotation = (i32::from(o.rotation) + 90 * turns).rem_euclid(360) as u16;
                }
                return;
            }
            if i > 0 && (o.kind == Kind::Text || o.aperture()) {
                artwork::resize(o, i, at);
                return;
            }
            if o.kind == Kind::Dimension {
                let i = if i == 4 { 2 } else { i };
                if i == 2
                    && let Some(m) = &mut o.mark
                    && m.form == Form::Radial
                {
                    let a = o.points[0];
                    let b = o.points[1];
                    let (x, y) = ((at.x - a.x) as f64, (at.y - a.y) as f64);
                    let r = ((b.x - a.x) as f64).hypot((b.y - a.y) as f64);
                    let len = x.hypot(y);
                    if len > 0. && o.references[1].is_none() {
                        o.points[1] = Point::new(
                            a.x + (x * r / len).round() as i64,
                            a.y + (y * r / len).round() as i64,
                        )
                    }
                    m.leader_length = Some((len - r).max(0.).round() as i64)
                } else if i == 3 {
                    o.text_position = Some(at);
                    if let Some(m) = &mut o.mark {
                        m.text_position_mode = Some(2)
                    }
                } else {
                    o.points[i] = at
                }
                return;
            }
            if matches!(
                o.kind,
                Kind::KeepoutFill | Kind::KeepoutRegion | Kind::Cutout
            ) {
                if o.kind == Kind::Cutout && i < o.points.len() && self.corner != 0 {
                    self.round_or_miter(o, i, at);
                    return;
                }
                let mut v = if o.kind == Kind::Cutout {
                    o.points.clone()
                } else {
                    o.path()
                };
                let n = v.len();
                match (o.kind == Kind::KeepoutFill, i < n) {
                    (true, false) if i == ROTATE_FILL => {
                        let mut d = fixed::transform::Dimensions::read(&v);
                        let angle =
                            |p: Point| ((p.y - d.center.y) as f64).atan2((p.x - d.center.x) as f64);
                        if at != d.center && at != anchor {
                            d.degrees += (angle(at) - angle(anchor)).to_degrees();
                            v = d.corners()
                        }
                    }
                    (true, true) => fixed::transform::resize(&mut v, i, at),
                    (true, false) => fixed::transform::slide_fill(&mut v, i - n, at),
                    (false, true) => v[i] = at,
                    (false, false) if self.split => {
                        v.insert(i - n + 1, at);
                        if !o.corner_radii.is_empty() {
                            o.corner_radii.insert(i - n + 1, 0)
                        }
                    }
                    (false, false) => fixed::transform::slide(&mut v, i - n, at),
                }
                o.points = v;
            } else if o.arc() {
                o.points[i] = at
            } else {
                o.points[i].x += at.x - anchor.x;
                o.points[i].y += at.y - anchor.y
            }
            return;
        }
        if o.kind == Kind::Pad {
            o.rotation = (o.rotation + self.turns * 90) % 360;
        }
        let center = if o.arc() { o.points[0] } else { anchor };
        for q in o.points.iter_mut().chain(o.text_position.iter_mut()) {
            let (mut x, mut y) = (q.x - center.x, q.y - center.y);
            for _ in 0..self.turns {
                (x, y) = (-y, x)
            }
            q.x = center.x + if self.flip_x { -x } else { x } + at.x - anchor.x;
            q.y = center.y + if self.flip_y { -y } else { y } + at.y - anchor.y;
        }
        if o.arc() {
            o.clockwise ^= self.flip_x ^ self.flip_y
        }
    }
}
fn preview(p: &egui::Painter, v: &View, o: &Primitive) {
    let Some(&a) = o.points.first() else { return };
    if o.annotation() {
        if o.hidden_text() {
            return;
        }
        let color = if o.kind == Kind::Dimension {
            Color32::from_rgb(63, 244, 118)
        } else {
            Color32::YELLOW
        };
        if o.kind == Kind::Dimension && o.points.len() == 2 && o.anchors() == 3 {
            p.line_segment(
                [v.screen(o.points[0]), v.screen(o.points[1])],
                Stroke::new(1.5, color),
            );
        }
        paint_annotation(p, v, o, color);
        if let Some((side, knob)) = rotation_knob(o, v) {
            let stroke = Stroke::new(1., Color32::YELLOW);
            p.line_segment([side, knob], stroke);
            p.circle_stroke(knob, 4., stroke);
            for d in [egui::vec2(6., 0.), egui::vec2(0., 6.)] {
                p.line_segment([v.screen(a) - d, v.screen(a) + d], stroke);
            }
        }
        for (i, q) in handles(o).iter().enumerate() {
            let pos = v.screen(*q);
            if o.kind == Kind::Dimension && !o.mark.as_ref().is_some_and(|m| m.target()) {
                let stroke = Stroke::new(1.6, Color32::WHITE);
                if i < 2 && !(i == 1 && eda_engine::legend::marks::inside_radial(o)) {
                    p.rect_stroke(
                        Rect::from_center_size(pos, Vec2::splat(8.)),
                        0.,
                        stroke,
                        egui::StrokeKind::Outside,
                    );
                } else {
                    p.circle_stroke(pos, 5., stroke);
                }
            } else {
                p.circle_filled(pos, 3., Color32::YELLOW);
            }
        }
        return;
    }
    if o.stroke() || o.keepout() || o.cut() {
        paint(p, v, o, Color32::YELLOW);
        if let Some((side, knob)) = rotation_knob(o, v) {
            p.line_segment([side, knob], Stroke::new(1., Color32::YELLOW));
            p.circle_stroke(knob, 4., Stroke::new(2., Color32::YELLOW));
        }
        for pt in &handles(o) {
            p.circle_filled(v.screen(*pt), 3., Color32::YELLOW);
        }
        return;
    }
    if o.aperture() {
        for pt in handles(o) {
            p.circle_filled(v.screen(pt), 3., Color32::YELLOW);
        }
    }
    let pos = v.screen(a);
    let scale = v.camera.scale / NATIVE_PER_MM;
    let (w, h) = o.dimensions();
    let size = Vec2::new(w as f32, h as f32) * scale;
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
fn drawing_visible(s: &ProjectState, o: &Primitive) -> bool {
    matches!(o.face,Face::Drawing(id) if !o.ink.hidden&&s.pcb.board.drawings.get(id).is_some_and(|l|l.style.visible))
}
pub(super) fn hit(o: &Primitive, v: &View, pos: Pos2) -> bool {
    if o.annotation() {
        return eda_engine::legend::marks(o).into_iter().any(|l| {
            segment_distance([screen_pt(v, l.from), screen_pt(v, l.to)], pos)
                < 4. + l.width as f32 / NATIVE_PER_MM * v.camera.scale / 2.
        });
    }
    if o.stroke() || o.keepout() || o.cut() {
        if o.region() || o.ink.fill {
            let path = o.path();
            if o.cut() {
                return path
                    .iter()
                    .zip(path.iter().cycle().skip(1))
                    .any(|(a, b)| segment_distance([v.screen(*a), v.screen(*b)], pos) < 4.)
                    || eda_engine::geometry::inside_polygon(
                        v.native(pos, 0.).into(),
                        &path.iter().copied().map(Into::into).collect::<Vec<_>>(),
                    );
            }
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
    let (w, h) = o.dimensions();
    let size = Vec2::new(w as f32, h as f32) * v.camera.scale / NATIVE_PER_MM;
    Rect::from_center_size(v.screen(o.points[0]), size)
        .expand(3.)
        .contains(pos)
}
fn screen_pt(v: &View, q: eda_engine::geometry::P) -> Pos2 {
    v.screen(Point::new(q.x.round() as i64, q.y.round() as i64))
}
fn paint_annotation(p: &egui::Painter, v: &View, o: &Primitive, color: Color32) {
    let color = if o.caption.as_ref().is_some_and(|c| c.display.is_err()) {
        Color32::LIGHT_RED
    } else {
        color
    };
    for l in eda_engine::legend::marks(o) {
        draw_track_segment(
            p,
            [screen_pt(v, l.from), screen_pt(v, l.to)],
            (l.width as f32 / NATIVE_PER_MM * v.camera.scale).max(1.),
            color,
        );
    }
}
pub(super) fn drawings(p: &egui::Painter, s: &ProjectState, v: &View, visible: [bool; 3]) {
    for o in s
        .pcb
        .board
        .primitives
        .iter()
        .chain(&eda_engine::drawings::placed(s))
        .filter(|o| o.layers() == 0 && !o.cut())
    {
        let color = match o.face {
            Face::Drawing(id) => {
                if !o.ink.hidden
                    && let Some(color) = s
                        .pcb
                        .board
                        .drawings
                        .get(id)
                        .and_then(|l| footprint_layers::paint(l.style))
                {
                    if o.ink.fill {
                        let pts = o
                            .path()
                            .into_iter()
                            .map(|q| v.screen(q))
                            .collect::<Vec<_>>();
                        p.add(egui::Shape::mesh(board_fill(&pts, color)));
                    }
                    paint_annotation(p, v, o, color);
                }
                continue;
            }
            _ if !visible[artwork::annotation(o)] => continue,
            Face::Mechanical if o.kind == Kind::Dimension => Color32::from_rgb(222, 238, 205),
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
    for o in s.pcb.board.primitives.iter().filter(|o| {
        o.stroke()
            || o.keepout()
            || o.cut()
            || o.copper_text()
            || o.mark.as_ref().is_some_and(|m| m.film == Film::Drawing)
    }) {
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
        if o.copper_text() || o.mark.is_some() {
            paint_annotation(p, v, o, color)
        } else {
            paint(p, v, o, color);
        }
    }
}
impl DesktopApp {
    pub(super) fn primitive_visible(&self, s: &ProjectState, o: &Primitive) -> bool {
        if matches!(o.face, Face::Drawing(_)) {
            return drawing_visible(s, o);
        }
        let side = usize::from(o.face == Face::Bottom);
        match o.kind {
            Kind::Text if o.copper_text() => !o.hidden_text() && o.layers() & self.pick_mask() != 0,
            Kind::Dimension if o.layers() != 0 => self.visible_mark(o),
            Kind::Text | Kind::Dimension => {
                !o.hidden_text() && self.annotation_visible[artwork::annotation(o)]
            }
            Kind::Mask => self.mask_visible[side],
            Kind::Paste => self.paste_visible[side],
            _ => {
                o.layers() == 0
                    || (o.face == Face::Multi && (o.keepout() || self.pick_mask() != 0))
                    || (o.face == face(self.layer) && self.pick_layer(self.layer))
            }
        }
    }
    pub(super) fn picked_primitive(&mut self, id: Id) -> bool {
        if self
            .state
            .as_ref()
            .is_some_and(|s| s.pcb.pattern(id).is_some())
        {
            return false;
        }
        let Some(p) = self
            .state
            .as_ref()
            .and_then(|s| s.pcb.board.primitives.iter().find(|o| o.id == id))
            .cloned()
        else {
            return false;
        };
        self.selection.replace(None);
        self.fixed = Default::default();
        self.graphics = Default::default();
        self.primitive = Editor {
            draft: Some(p.clone()),
            original: Some(p),
            ..Default::default()
        };
        self.reveal(PanelTab::Properties);
        true
    }
    pub(super) fn cutout_menu(&mut self, ui: &mut egui::Ui) {
        for k in [Kind::Cutout, Kind::Slot] {
            if ui.button(label(k)).clicked() {
                self.start_primitive(k);
                ui.close();
            }
        }
    }
    fn other_arcs(&mut self, ui: &mut egui::Ui, k: Kind) {
        for mode in [ArcMode::Edge, ArcMode::Any, ArcMode::Circle] {
            if ui.button(mode.label()).clicked() {
                self.start_primitive(k);
                self.primitive.arc_mode = mode;
                ui.close()
            }
        }
    }
    fn visible_mark(&self, o: &Primitive) -> bool {
        let side = usize::from(o.face == Face::Bottom);
        !o.hidden_text()
            && o.mark.as_ref().is_some_and(|m| match m.film {
                Film::Mask => self.mask_visible[side],
                Film::Paste => self.paste_visible[side],
                Film::Drawing => self.pick_mask() & o.layers() != 0,
            })
    }
    pub(super) fn primitive_menu(&mut self, ui: &mut egui::Ui) {
        if self.pcb_ui.outline.planning {
            self.cutout_menu(ui)
        }
        ui.menu_button("Dimension", |ui| {
            for (name, form) in [
                ("Linear", Form::Linear),
                ("Radial", Form::Radial),
                ("Center", Form::Center),
                ("Leader", Form::Leader),
                ("Alignment Target", Form::Plus),
            ] {
                if ui.button(name).clicked() {
                    self.start_primitive(Kind::Dimension);
                    let o = self.primitive.draft.as_mut().unwrap();
                    o.mark = Some(Box::new(Mark {
                        form,
                        override_value: (form == Form::Leader).then(|| "Note".into()),
                        ..Default::default()
                    }));
                    if form == Form::Plus {
                        o.height = 1968504;
                        o.width = 19685
                    }
                    ui.close()
                }
            }
        });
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
                if k == Kind::KeepoutArc {
                    self.other_arcs(ui, k);
                }
            }
        });
        for k in [
            Kind::Pad,
            Kind::Via,
            Kind::Line,
            Kind::Arc,
            Kind::Text,
            Kind::Mask,
            Kind::Paste,
        ] {
            if match k {
                Kind::Pad => shortcuts::access(ui, "&Pad", ""),
                Kind::Via => shortcuts::access(ui, "&Via", ""),
                _ => ui.button(label(k)).clicked(),
            } {
                self.start_primitive(k);
                ui.close();
            }
            if k == Kind::Arc {
                self.other_arcs(ui, k);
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
        self.placement_layer(&mut item);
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
            } else {
                face(self.layer)
            };
            self.placement_layer(&mut item);
            if item.layers() == 0 {
                self.annotation_visible[artwork::annotation(&item)] = true;
            }
            item.mirror_x = matches!(item.face, Face::BottomOverlay | Face::Bottom);
            if k == Kind::Text {
                item.text = "String".into();
                if !matches!(item.face, Face::Drawing(_)) {
                    item.caption = Some(Default::default());
                }
            }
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
        }
        self.primitive = Editor {
            placing: true,
            auto: item.land(),
            single: !item.polygon(),
            forward: true,
            radius: 196850,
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
        let style = self.primitive.style();
        if self.primitive.draft.is_none() {
            return false;
        }
        if let Some(old) = &self.primitive.original
            && !s.pcb.board.primitives.contains(old)
        {
            self.primitive = Editor::default();
            return false;
        }
        if !self.primitive.group.is_empty() {
            ui.strong(format!("{} copper strings", 1 + self.primitive.group.len()));
            ui.label("Drag a selected string to move the group. Shift+click to change selection.");
            if ui.button("Clear selection").clicked() {
                self.primitive = Editor::default();
            }
            return true;
        }
        if self.review_controls(ui, s) {
            return true;
        }
        let Some(o) = self.primitive.draft.as_mut() else {
            return false;
        };
        if let Some(id) = captions::parent(ui, s, o) {
            self.primitive = Default::default();
            self.selection.replace(Some(id));
            return true;
        }
        if o.mark.is_some()
            && let Some(id) = o.caption_owner()
            && self.primitive.editing_owner != Some(id)
        {
            if ui.button("Edit footprint dimension").clicked() {
                self.primitive.editing_owner = Some(id)
            }
            return true;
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
            if self.primitive.placing
                && matches!(
                    o.kind,
                    Kind::KeepoutTrack | Kind::Line | Kind::KeepoutRegion | Kind::Cutout
                )
            {
                ui.label(format!(
                    "{} · Shift+Space cycles · Space reverses",
                    style.label()
                ));
                ui.checkbox(&mut self.primitive.single, "One edge + look-ahead (1)");
                if style.curved() {
                    length(ui, "Radius", &mut self.primitive.radius)
                }
            }
            if self.primitive.placing && o.arc() {
                ui.label(self.primitive.arc_mode.label());
            }
            if o.land() {
                ui.toggle_value(&mut self.primitive.assigning, "Assign Net · pick object");
                ui.collapsing("Local sizes", |ui| {
                    if o.kind == Kind::Via {
                        for (d, h) in [(600, 300), (800, 400), (1000, 500)] {
                            if ui.button(format!("{d} / {h} µm")).clicked() {
                                o.width = eda_model::stack::native_um(d);
                                o.drill = eda_model::stack::native_um(h);
                            }
                        }
                    } else {
                        for (w, h) in [(1500, 1000), (1500, 1500), (1600, 1600)] {
                            if ui.button(format!("{w} × {h} µm")).clicked() {
                                o.width = eda_model::stack::native_um(w);
                                o.height = eda_model::stack::native_um(h);
                            }
                        }
                    }
                });
            }
            if o.stroke() || matches!(o.kind, Kind::KeepoutTrack | Kind::KeepoutArc) {
                ui.toggle_value(&mut self.primitive.picker, "Width picker · Shift+W");
                if self.primitive.picker {
                    ui.horizontal_wrapped(|ui| {
                        for w in [150, 200, 250, 300, 500, 1000] {
                            if ui.button(format!("{w} µm")).clicked() {
                                o.width = eda_model::stack::native_um(w);
                                self.primitive.picker = false
                            }
                        }
                    });
                }
            }
            fields(
                ui,
                s,
                o,
                (self.primitive.placing && o.land()).then_some(&mut self.primitive.auto),
            );
        }
        if o.aperture() && self.primitive.placing {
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
            if o.kind == Kind::KeepoutFill {
                let mut d = fixed::transform::Dimensions::read(&o.path());
                let old = (d.center, d.width, d.height, d.degrees);
                length(ui, "Center X", &mut d.center.x);
                length(ui, "Center Y", &mut d.center.y);
                length(ui, "Width", &mut d.width);
                length(ui, "Height", &mut d.height);
                ui.add(egui::DragValue::new(&mut d.degrees).suffix("°"));
                if (d.center, d.width, d.height, d.degrees) != old {
                    o.points = d.corners()
                }
            } else {
                let count = o.points.len();
                for (i, p) in o.points.iter_mut().enumerate() {
                    ui.label(format!("Point {}", i + 1));
                    if o.kind == Kind::Cutout && o.profile.is_empty() {
                        let mut r = o.corner_radii.get(i).copied().unwrap_or(0);
                        length(ui, "Arc radius", &mut r);
                        if r != 0 || !o.corner_radii.is_empty() {
                            o.corner_radii.resize(count, 0);
                            o.corner_radii[i] = r
                        }
                    }
                    length(ui, "X", &mut p.x);
                    length(ui, "Y", &mut p.y);
                }
            }
            let id = o.id;
            let parameters = o.caption.is_some();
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
            if parameters && self.primitive.draft.is_some() {
                self.text_parameters(ui, s);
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
        let text_layer = item
            .as_ref()
            .filter(|p| p.copper_text())
            .and_then(|p| p.face.signal_layer());
        if let Some(old) = &self.primitive.original
            && old.mark.is_some()
            && old.caption_owner().is_some()
            && self.primitive.editing_owner != old.caption_owner()
        {
            self.status = "Choose Edit footprint dimension first".into();
            return false;
        }
        if self.execute_result(Command::EditPrimitive { object_id, item }) {
            if let Some(l) = text_layer {
                self.activate_layer(l);
            }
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
        if self.tab != Tab::Pcb || (self.primitive.draft.is_none() && !self.primitive.detached) {
            return false;
        }
        if ui.ctx().text_edit_focused() || egui::Popup::is_any_open(ui.ctx()) {
            return true;
        }
        let key = |k| ui.input(|i| i.key_pressed(k));
        if key(egui::Key::Escape) {
            if self.primitive.assigning {
                self.primitive.assigning = false
            } else {
                self.finish_primitive();
            }
            return true;
        }
        if !self.primitive.group.is_empty() {
            return true;
        }
        let shift = ui.input(|i| i.modifiers.shift);
        if self.primitive.placing || self.primitive.drag.is_some() {
            self.artwork_keys(ui)
        }
        if self.primitive.drag.is_some()
            && let Some(o) = &self.primitive.draft
        {
            if o.kind == Kind::Cutout && shift && key(egui::Key::Space) {
                self.primitive.corner = (self.primitive.corner + 1) % 3;
                self.status = ["Move Corner", "Miter", "Arc"][self.primitive.corner].into();
                return true;
            }
            if o.annotation() || o.aperture() {
                return true;
            }
        }
        if self.primitive.drag.is_some() {
            self.primitive.flip_x ^= key(egui::Key::X);
            self.primitive.flip_y ^= key(egui::Key::Y);
            if key(egui::Key::Space)
                && (self.primitive.detached
                    || self.primitive.drag.is_some_and(|(_, copy, _)| copy)
                    || self
                        .primitive
                        .original
                        .as_ref()
                        .is_none_or(|o| o.kind != Kind::Pad))
            {
                self.primitive.turns = (self.primitive.turns + if shift { 3 } else { 1 }) % 4
            }
            return true;
        }
        if let Some(path) = &mut self.primitive.border {
            if key(egui::Key::Backspace) {
                path.pop();
            }
            return true;
        }
        if self.primitive.placing {
            if key(egui::Key::Backspace) {
                self.back_step();
                return true;
            }
            let o = self.primitive.draft.as_mut().unwrap();
            if matches!(
                o.kind,
                Kind::Line | Kind::KeepoutTrack | Kind::KeepoutRegion | Kind::Cutout
            ) {
                if key(egui::Key::Space) {
                    if shift {
                        self.primitive.mode = if o.polygon() {
                            (self.primitive.mode + 2) % 6
                        } else {
                            (self.primitive.mode + 1) % 5
                        };
                    } else {
                        self.primitive.forward ^= true
                    }
                }
                if key(egui::Key::Num1) {
                    self.primitive.single ^= true
                }
                if key(egui::Key::Comma) || key(egui::Key::Period) {
                    let step = if shift { 196850 } else { 19685 };
                    self.primitive.radius = (self.primitive.radius
                        + if key(egui::Key::Comma) { -step } else { step })
                    .clamp(1, 400_000_000);
                }
            }
            if shift && key(egui::Key::W) {
                self.primitive.picker ^= true
            }
            if (o.stroke() || o.keepout() || o.kind == Kind::Pad)
                && ((key(egui::Key::L) && (!o.arc() || o.points.is_empty()))
                    || key(egui::Key::Plus)
                    || key(egui::Key::Minus))
                && let Some(s) = &self.state
            {
                let mut layers = s
                    .pcb
                    .board
                    .layers()
                    .into_iter()
                    .filter(|l| s.pcb.board.signal(*l))
                    .map(face)
                    .collect::<Vec<_>>();
                if o.stroke() {
                    layers.extend(
                        s.pcb
                            .board
                            .drawings
                            .layers
                            .iter()
                            .flat_map(|m| m.sides())
                            .filter(|(_, l)| l.style.visible)
                            .map(|(id, _)| Face::Drawing(id)),
                    )
                }
                if o.keepout() {
                    layers.push(Face::Multi)
                }
                let i = layers.iter().position(|l| *l == o.face).unwrap_or(0);
                if !layers.is_empty() {
                    o.face = layers[(i + if key(egui::Key::Minus) {
                        layers.len() - 1
                    } else {
                        1
                    }) % layers.len()]
                }
            }

            if key(egui::Key::Space) {
                let o = self.primitive.draft.as_mut().unwrap();
                if o.arc() && self.primitive.arc_mode != ArcMode::Circle {
                    o.clockwise = !o.clockwise;
                } else if o.kind == Kind::Pad {
                    o.rotation = (o.rotation + if shift { 270 } else { 90 }) % 360;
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
            if p.polygon()
                && let Some(index) = self.primitive.vertex
            {
                let mut next = p.clone();
                next.points.remove(index);
                if !next.corner_radii.is_empty() {
                    next.corner_radii.remove(index);
                }
                self.commit_primitive(Some(p.id), Some(next));
            } else {
                self.commit_primitive(Some(p.id), None);
            }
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
            || self.fixed_busy()
        {
            return false;
        }
        if self.primitive.assigning {
            if r.secondary_clicked() {
                self.primitive.assigning = false
            } else if r.clicked()
                && let Some(pos) = r.hover_pos()
            {
                let nets = fixed::pick_nets(s, self.layer, v.native(pos, 0.).into());
                if nets.len() == 1 {
                    self.primitive.draft.as_mut().unwrap().net_id = nets.into_iter().next();
                    self.primitive.auto = false;
                    self.primitive.assigning = false;
                    self.status = "Net selected · Apply or resume placement".into()
                } else {
                    self.status = "Pick a single assigned net".into()
                }
            }
            return true;
        }
        let cursor = self.navigation.hover(r).map(|q| v.native(q, self.grid));
        if (self.primitive.drag.is_some() || self.primitive.detached) && r.secondary_clicked() {
            self.reset_editor_interaction();
            return true;
        }
        if self.primitive.border.is_some() {
            if self
                .primitive
                .original
                .as_ref()
                .is_some_and(|o| s.pcb.board.primitives.contains(o))
            {
                self.modify_border(r, p, v)
            } else {
                self.primitive = Default::default()
            }
            return true;
        }
        if self.primitive.placing {
            if self.placement_paused {
                if let Some(item) = self.primitive.dimension_preview() {
                    preview(p, v, &item);
                }
                return true;
            }
            if r.secondary_clicked() {
                self.finish_primitive();
                return true;
            }
            if let Some(mut at) = cursor {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                let click = r.clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Enter))
                        && !ui.ctx().text_edit_focused();
                if self.place_path(p, v, at, click) {
                    return true;
                }
                let mut item = self.primitive.draft.clone().unwrap();
                if self.primitive.fill {
                    if let Some(a) = self.primitive.first {
                        item.width = (a.x - at.x).abs();
                        item.height = (a.y - at.y).abs();
                        if matches!(item.rotation, 90 | 270) {
                            std::mem::swap(&mut item.width, &mut item.height)
                        }
                        at = Point::new((a.x + at.x) / 2, (a.y + at.y) / 2);
                    } else {
                        p.circle_filled(v.screen(at), 4., Color32::YELLOW);
                        if click {
                            self.primitive.first = Some(at);
                            self.status = "Choose opposite corner".into()
                        }
                        return true;
                    }
                }
                if item.mark.as_ref().is_some_and(|m| m.target()) {
                    self.status = "Place alignment target · Tab for properties".into()
                } else if item.kind == Kind::Dimension {
                    let i = item.points.len();
                    let hint = if i < 2 {
                        self.snap_dimension(s, v, p, &mut at, &mut item, i)
                    } else {
                        "Set extension".into()
                    };
                    self.primitive.dimension_cursor = Some(at);
                    item.points.push(at);
                    let stage = match i {
                        0 => "Choose first reference",
                        1 => "Choose second reference",
                        _ if item.mark.as_ref().is_some_and(|m| m.form == Form::Leader) => {
                            "Place caption"
                        }
                        _ => "Set offset",
                    };
                    let layer = match item.face {
                        Face::Drawing(id) => s
                            .pcb
                            .board
                            .drawings
                            .get(id)
                            .map_or_else(|| "Missing layer".into(), |l| l.name.clone()),
                        f => format!("{f:?}"),
                    };
                    let value = item
                        .value()
                        .filter(|v| !v.is_empty())
                        .map(|v| {
                            if item.mark.as_ref().is_some_and(|m| {
                                m.unit_mode() == 0
                                    && m.form != Form::Leader
                                    && m.form != Form::Center
                            }) {
                                use eda_model::primitive::Units;
                                let unit = match item.units {
                                    Units::Mm | Units::Auto => "mm",
                                    Units::Mil => "mil",
                                    Units::Inch => "in",
                                    Units::Cm => "cm",
                                };
                                format!("{v} {unit}")
                            } else {
                                v
                            }
                        })
                        .unwrap_or_else(|| {
                            format!(
                                "X {}  Y {} mm",
                                selection::width_mm(at.x - self.pcb_ui.origin.x),
                                selection::width_mm(at.y - self.pcb_ui.origin.y)
                            )
                        });
                    self.status = format!("{stage} · {value} · {layer}");
                    let mut avoid = handles(&item)
                        .into_iter()
                        .map(|q| Rect::from_center_size(v.screen(q), Vec2::splat(14.)))
                        .collect::<Vec<_>>();
                    if let Some([a, b]) = eda_engine::legend::marks::linear_handles(&item) {
                        avoid.push(Rect::from_two_pos(v.screen(a), v.screen(b)).expand(8.));
                    }
                    canvas_feedback(
                        p,
                        self.feedback_canvas(ui, r.rect),
                        v.screen(at),
                        &format!(
                            "{}\n{hint} · {:?} · ± layers · Tab properties",
                            self.status, item.axis
                        ),
                        &avoid,
                    );
                    item.points.pop();
                }
                if item.land()
                    && ui.input(|i| i.modifiers.alt)
                    && let Some(start) = self.primitive.anchor
                {
                    at = constrain(start, at)
                }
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
                let mut conflict = false;
                if item.land() {
                    let nets = eda_engine::primitive::touching_nets(s, &item);
                    if self.primitive.auto {
                        if nets.len() > 1 {
                            self.status =
                                "Multiple nets · choose a net or No Net in Properties".into();
                            preview(p, v, &item);
                            return true;
                        }
                        item.net_id = nets.into_iter().next();
                    } else {
                        conflict = nets.iter().any(|n| Some(*n) != item.net_id)
                    }
                    self.status = format!(
                        "{} · {}{}",
                        label(item.kind),
                        fixed::label(s, item.net_id),
                        if conflict {
                            " · foreign copper contact · check DRC"
                        } else {
                            ""
                        }
                    );
                }
                captions::resolve(s, &mut item);
                if item.kind == Kind::Text || item.aperture() {
                    self.status = format!(
                        "{} · {:?} · {}° · L flip · ± layers · Tab properties",
                        label(item.kind),
                        item.face,
                        item.text_angle()
                    );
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
                            _ => "Click endpoint",
                        }
                        .into();
                        self.primitive.draft = Some(item);
                    } else if self.commit_primitive(None, Some(item)) {
                        self.primitive.anchor = Some(at);
                        self.primitive.first = None;
                        self.primitive.draft.as_mut().unwrap().references = [None; 2];
                        if conflict {
                            self.status = "Placed on foreign copper · check DRC".into()
                        }
                        self.primitive.draft.as_mut().unwrap().points.clear();
                    }
                }
            }
            return true;
        }
        if let Some(ref o) = self.primitive.original {
            if !s.pcb.board.primitives.contains(o) {
                self.primitive = Editor::default();
            } else {
                let side = usize::from(o.face == Face::Bottom);
                let hidden = match o.kind {
                    _ if matches!(o.face, Face::Drawing(_)) => !drawing_visible(s, o),
                    Kind::Dimension if o.layers() != 0 => !self.visible_mark(o),
                    Kind::Mask => !self.mask_visible[side],
                    Kind::Paste => !self.paste_visible[side],
                    Kind::Text if o.copper_text() => o.layers() & self.pick_mask() == 0,
                    Kind::Text | Kind::Dimension => {
                        !self.annotation_visible[artwork::annotation(o)]
                    }
                    _ => false,
                };
                if !hidden {
                    preview(p, v, o);
                }
                if o.polygon()
                    && let Some(i) = self.primitive.vertex
                {
                    p.circle_filled(v.screen(o.points[i]), 5., Color32::RED);
                }
            }
        }
        if self.text_group_gesture(ui, r, p, v, s) {
            return true;
        }
        let drag = r.drag_started_by(egui::PointerButton::Primary);
        if drag
            && self.selection.ids.len() > 1
            && ui
                .input(|i| i.pointer.press_origin())
                .is_some_and(|q| s.pcb.board.primitives.iter().any(|o| hit(o, v, q)))
        {
            self.status = "Select one free object before dragging".into();
            return true;
        }
        if self.primitive.drag.is_none() && (drag || r.clicked()) {
            let pos = if drag {
                ui.input(|i| i.pointer.press_origin())
            } else {
                r.hover_pos()
            };
            let visible = |o: &Primitive| self.primitive_visible(s, o);
            let handle = pos.and_then(|q| {
                self.primitive.original.as_ref().and_then(|o| {
                    (self.allows(o.id)
                        && self.pcb_ui.filter.primitive(o.kind)
                        && visible(o)
                        && (o.stroke() || o.keepout() || o.cut() || o.annotation() || o.aperture()))
                    .then(|| {
                        if rotation_knob(o, v).is_some_and(|(_, knob)| q.distance(knob) < 8.) {
                            return Some((o.id, ROTATE_FILL));
                        }
                        let handles = handles(o);
                        let nearest = handles
                            .iter()
                            .enumerate()
                            .map(|(i, pt)| (i, q.distance(v.screen(*pt))))
                            .filter(|&(_, d)| d < 6.)
                            .min_by(|a, b| a.1.total_cmp(&b.1))
                            .map(|(i, _)| {
                                (
                                    o.id,
                                    if eda_engine::legend::marks::inside_radial(o) {
                                        [1, 3][i]
                                    } else {
                                        i
                                    },
                                )
                            });
                        if drag && nearest.is_none() && o.kind == Kind::Cutout {
                            let n = o.points.len();
                            return (0..n)
                                .find(|&i| {
                                    segment_distance(
                                        [v.screen(o.points[i]), v.screen(o.points[(i + 1) % n])],
                                        q,
                                    ) < 5.
                                })
                                .map(|i| (o.id, i + n));
                        }
                        nearest
                    })
                    .flatten()
                })
            });
            if let Some(q) = pos
                && !drag
                && handle.is_none()
                && !self.primitive.detached
                && self.preferences.popup_enabled
            {
                let mut choices = s
                    .pcb
                    .board
                    .primitives
                    .iter()
                    .enumerate()
                    .rev()
                    .filter(|(_, o)| {
                        self.allows(o.id)
                            && self.pcb_ui.filter.primitive(o.kind)
                            && visible(o)
                            && s.pcb.pattern(o.id).is_none()
                            && hit(o, v, q)
                            && self.admit(guarded_kind(o.kind), false)
                    })
                    .map(|(i, o)| {
                        (
                            o.id,
                            format!(
                                "{} {} · {}",
                                label(o.kind),
                                i + 1,
                                if let Face::Drawing(id) = o.face {
                                    s.pcb
                                        .board
                                        .drawings
                                        .get(id)
                                        .map_or("Missing layer", |l| l.name.as_str())
                                } else if o.keepout() {
                                    "Keepout"
                                } else if o.caption.is_some() {
                                    o.lettering()
                                } else {
                                    fixed::label(s, o.net_id)
                                }
                            ),
                        )
                    })
                    .collect::<Vec<_>>();
                if !choices.is_empty() {
                    choices.extend(self.primary_candidates(s, v, q));
                    choices.extend(
                        s.pcb
                            .board
                            .fixed_copper
                            .iter()
                            .enumerate()
                            .filter(|(_, f)| {
                                self.hits_fixed(f, v, q)
                                    && self.admit(fixed::guarded_kind(f.kind), false)
                            })
                            .map(|(i, f)| {
                                (
                                    f.id,
                                    format!(
                                        "Fixed copper {} · {}",
                                        i + 1,
                                        fixed::label(s, f.net_id)
                                    ),
                                )
                            }),
                    );
                    if choices.len() > 1 {
                        self.primitive = Default::default();
                        self.fixed = Default::default();
                        self.pcb_ui.picker_toggle = false;
                        self.pcb_ui.picker = Some((q, choices));
                        return true;
                    }
                }
            }
            let picked = pos.and_then(|q| {
                // A popup choice establishes the drag target even when a
                // dimension extension is painted over the selected owner.
                let selected = self.primitive.original.as_ref().filter(|o| {
                    drag && self.allows(o.id)
                        && self.pcb_ui.filter.primitive(o.kind)
                        && visible(o)
                        && s.pcb.pattern(o.id).is_none()
                        && hit(o, v, q)
                });
                s.pcb
                    .board
                    .primitives
                    .iter()
                    .find(|o| handle.is_some_and(|h| h.0 == o.id))
                    .or(selected)
                    .or_else(|| {
                        s.pcb.board.primitives.iter().rev().find(|o| {
                            self.allows(o.id)
                                && self.pcb_ui.filter.primitive(o.kind)
                                && visible(o)
                                && s.pcb.pattern(o.id).is_none()
                                && hit(o, v, q)
                                && (self.primitive.detached
                                    || self.admit(guarded_kind(o.kind), false))
                        })
                    })
            });
            let picked = picked.cloned();
            if picked.is_none() && self.keep_blank() && !self.primitive.detached {
                return false;
            }
            let editing_owner = self.primitive.editing_owner;
            let detached = self.primitive.detached;
            if detached && picked.is_none() {
                self.status = "Choose a free object · Esc cancels".into();
                return true;
            }
            self.primitive = Editor {
                editing_owner,
                detached,
                ..Default::default()
            };
            if let Some(pos) = pos
                && let Some(o) = &picked
            {
                self.selection.replace(None);
                self.fixed = Default::default();
                self.graphics = Default::default();
                if o.kind == Kind::Cutout
                    && handle.is_some_and(|h| o.corner_radii.get(h.1).is_some_and(|r| *r > 0))
                {
                    self.primitive.corner = 2
                }
                self.primitive.vertex = handle.map(|h| h.1).filter(|i| *i < o.points.len());
                self.primitive.original = Some(o.clone());
                self.primitive.draft = Some(o.clone());
                self.reveal(PanelTab::Properties);
                if o.mark.is_some()
                    && o.caption_owner().is_some()
                    && o.caption_owner() != editing_owner
                {
                    self.status = "Footprint dimension · edit through Properties".into();
                    return true;
                }
                if (drag || detached) && !o.locked {
                    self.primitive.split = ui.input(|i| i.modifiers.ctrl)
                        && handle.is_some_and(|h| o.polygon() && h.1 >= o.points.len());
                    self.primitive.drag = Some((
                        v.native(
                            pos,
                            if handle.is_some_and(|h| h.1 == ROTATE_FILL) {
                                0.
                            } else {
                                self.grid
                            },
                        ),
                        ui.input(|i| i.modifiers.ctrl) && !self.primitive.split,
                        handle
                            .filter(|h| {
                                h.0 == o.id
                                    && !detached
                                    && !((o.arc() || o.kind == Kind::Text || o.aperture())
                                        && h.1 == 0)
                            })
                            .map(|h| h.1),
                    ));
                }
                self.status = if o.locked {
                    "Locked · unlock in Properties"
                } else if detached {
                    "Click destination · Esc cancels"
                } else if o.kind == Kind::Dimension
                    && o.mark.as_ref().is_none_or(|m| m.form == Form::Linear)
                {
                    "Drag either arrow for extension, text to reposition, or a square to retarget"
                } else {
                    "Drag to move · Ctrl+drag to copy · Delete to remove"
                }
                .into();
                return true;
            }
        }
        if let Some((anchor, copy, handle)) = self.primitive.drag {
            let mut o = self.primitive.draft.clone().unwrap();
            if let Some(at) = r
                .interact_pointer_pos()
                .or_else(|| r.hover_pos())
                .map(|pos| {
                    v.native(
                        pos,
                        if handle == Some(ROTATE_FILL) {
                            0.
                        } else {
                            self.grid
                        },
                    )
                })
            {
                let at = if ui.input(|i| i.modifiers.alt) {
                    constrain(anchor, at)
                } else {
                    at
                };
                let mut at = at;
                if o.kind == Kind::Dimension {
                    if copy {
                        if let Some(m) = &mut o.mark {
                            m.owner = None
                        }
                        o.references = [None; 2]
                    }
                    if let Some(i @ 0..2) = handle
                        && !o
                            .mark
                            .as_ref()
                            .is_some_and(|m| m.target() || m.owner.is_some())
                    {
                        self.status = self.snap_dimension(s, v, p, &mut at, &mut o, i)
                    }
                    if handle.is_none()
                        && (o.references != [None; 2] || o.caption_owner().is_some())
                    {
                        self.status =
                            "Attached dimension · drag text or arrowheads, or move the owners"
                                .into();
                        if r.drag_stopped() || r.clicked() {
                            self.primitive = Editor::default()
                        }
                        return true;
                    }
                }
                self.primitive.transform(&mut o, anchor, at, handle);
                captions::resolve(s, &mut o);
                if o.kind == Kind::KeepoutFill && o.path().len() == 4 {
                    let d = fixed::transform::Dimensions::read(&o.path());
                    self.status = format!(
                        "{} × {} mm · {:.3}°",
                        selection::width_mm(d.width),
                        selection::width_mm(d.height),
                        d.degrees
                    );
                }
                preview(p, v, &o);
                if r.drag_stopped() || self.primitive.detached && r.clicked() {
                    let attached = !copy
                        && !self.primitive.detached
                        && o.kind == Kind::Pad
                        && o.rotation == self.primitive.original.as_ref().unwrap().rotation;
                    self.primitive.drag = None;
                    self.primitive.detached = false;
                    if attached {
                        if self.execute_result(Command::DragFreePad {
                            id: o.id,
                            position: o.points[0],
                        }) {
                            self.primitive = Editor::default()
                        }
                    } else {
                        self.commit_primitive((!copy).then_some(o.id), Some(o));
                    }
                }
            } else if r.drag_stopped() {
                self.primitive.drag = None
            }
            return true;
        }
        false
    }
}
fn constrain(a: Point, b: Point) -> Point {
    corner_path(
        a,
        b,
        CornerStyle::Track45,
        (b.x - a.x).abs().min((b.y - a.y).abs()) * 2 > (b.x - a.x).abs().max((b.y - a.y).abs()),
    )
    .first()
    .copied()
    .unwrap_or(a)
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
            Kind::Arc | Kind::Line => self.tracks,
            Kind::KeepoutTrack | Kind::KeepoutArc | Kind::KeepoutFill | Kind::KeepoutRegion => {
                self.other
            }

            Kind::Text => self.string,
            Kind::Dimension => self.dimension,
            Kind::Mask => self.mask,
            Kind::Paste => self.paste,
            Kind::Slot => self.slot,
            Kind::Cutout => self.cutout,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotation_knob_keeps_rectangular_fill_and_rejects_collapsed_resize() {
        let mut o = Primitive {
            kind: Kind::KeepoutFill,
            points: vec![Point::new(-200000, -100000), Point::new(200000, 100000)],
            width: 1,
            restrictions: [true; 5],
            ..Default::default()
        };
        let d = fixed::transform::Dimensions::read(&o.path());
        let view = View {
            pcb_origin: None,
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::splat(800.)),
            camera: Camera {
                center: Vec2::ZERO,
                scale: 100.,
                vertical: -1.,
            },
        };
        let (side, knob) = rotation_knob(&o, &view).unwrap();
        assert!((side.distance(knob) - 24.).abs() < 0.01);
        let anchor = view.native(knob, 0.);
        let editor = Editor::default();
        editor.transform(
            &mut o,
            anchor,
            Point::new(-anchor.y, anchor.x),
            Some(ROTATE_FILL),
        );
        assert!(o.valid());
        let next = fixed::transform::Dimensions::read(&o.path());
        assert_eq!(
            (next.width, next.height, next.center),
            (d.width, d.height, d.center)
        );
        assert!(((next.degrees - d.degrees).rem_euclid(360.) - 90.).abs() < 0.01);
        let opposite = o.points[2];
        editor.transform(&mut o, Point::default(), opposite, Some(0));
        assert!(!o.valid());
    }
}

#[test]
fn radial_grips_follow_caption_inside_circle() {
    let mut p = Primitive {
        kind: Kind::Dimension,
        face: Face::Mechanical,
        points: vec![Point::default(), Point::new(8_000_000, 0)],
        width: 40_000,
        height: 400_000,
        mark: Some(Box::new(Mark {
            form: Form::Radial,
            ..Default::default()
        })),
        ..Default::default()
    };
    assert_eq!(handles(&p).len(), 4);
    let caption = Point::new(4_000_000, 0);
    let editor = Editor::default();
    editor.transform(&mut p, Point::default(), caption, Some(3));
    assert_eq!(handles(&p), vec![p.points[1], caption]);
    let ink = eda_engine::legend::marks::ink(&p);
    assert!(
        ink.iter()
            .all(|l| l.from.x <= 8_000_000.0 && l.to.x <= 8_000_000.0)
    );
    editor.transform(&mut p, caption, Point::new(11_000_000, 0), Some(3));
    assert_eq!(handles(&p).len(), 4);
}

#[test]
fn dimension_reveal_keeps_both_grips_and_reference_points_without_repeated_panning() {
    let dim = Primitive {
        kind: Kind::Dimension,
        face: Face::Mechanical,
        points: vec![
            Point::new(-5_000_000, 0),
            Point::new(6_000_000, 0),
            Point::new(1_000_000, 3_000_000),
        ],
        width: 40_000,
        height: 400_000,
        mark: Some(Box::new(Mark {
            form: Form::Linear,
            ..Default::default()
        })),
        ..Default::default()
    };
    let mut editor = Editor {
        draft: Some(dim.clone()),
        ..Default::default()
    };
    let mut view = View {
        pcb_origin: Some(Point::default()),
        rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(680., 410.)),
        camera: Camera {
            center: Vec2::ZERO,
            scale: 30.,
            vertical: -1.,
        },
    };
    for x in [0., 260.] {
        let available = Rect::from_min_size(Pos2::new(x, 0.), Vec2::new(420., 410.));
        editor.reveal_dimension(&mut view, available, false);
        let grips = handles(&dim);
        assert_eq!(grips.len(), 5);
        assert!(
            grips
                .iter()
                .all(|pt| available.shrink(10.).contains(view.screen(*pt)))
        );
        view.camera.pan(Vec2::new(45., -2.));
        let before = view.camera;
        editor.reveal_dimension(&mut view, available, false);
        assert!(view.camera == before);
    }
    assert_eq!(editor.draft.as_ref(), Some(&dim));
}
