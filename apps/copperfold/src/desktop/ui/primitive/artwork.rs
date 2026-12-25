use super::*;
use eda_model::primitive::{Axis, Units};

const LAYERS: [(&str, Kind, Face); 7] = [
    ("Top Solder", Kind::Mask, Face::Top),
    ("Bottom Solder", Kind::Mask, Face::Bottom),
    ("Top Paste", Kind::Paste, Face::Top),
    ("Bottom Paste", Kind::Paste, Face::Bottom),
    ("Top Overlay", Kind::Text, Face::TopOverlay),
    ("Bottom Overlay", Kind::Text, Face::BottomOverlay),
    ("Mechanical 1", Kind::Text, Face::Mechanical),
];

pub(super) fn annotation(o: &Primitive) -> usize {
    match o.face {
        Face::TopOverlay => 0,
        Face::BottomOverlay => 1,
        _ => 2,
    }
}
fn normalize_aperture_face(o: &mut Primitive) {
    if o.aperture() && !matches!(o.face, Face::Top | Face::Bottom) {
        o.face = Face::Top;
    }
}
fn assign(o: &mut Primitive, i: usize) {
    let (_, kind, face) = LAYERS[i];
    if o.kind == Kind::Text && (o.face == Face::BottomOverlay) != (face == Face::BottomOverlay) {
        o.mirror_x ^= true
    }
    o.face = face;
    if o.aperture() {
        o.kind = kind
    }
}

impl DesktopApp {
    pub(in crate::desktop::ui) fn artwork_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(self.artwork.map_or("Artwork", |i| LAYERS[i].0), |ui| {
            for (i, (name, _, _)) in LAYERS.iter().enumerate() {
                if ui
                    .selectable_label(self.artwork == Some(i), *name)
                    .clicked()
                {
                    self.drawing_layers.active = None;
                    self.artwork = Some(i);
                    match i {
                        0 | 1 => self.mask_visible[i] = true,
                        2 | 3 => self.paste_visible[i - 2] = true,
                        _ => self.annotation_visible[i - 4] = true,
                    }
                    if self.primitive.placing
                        && let Some(o) = self.primitive.draft.as_mut()
                        && ((o.aperture() && i < 4) || (o.kind == Kind::Text && i >= 4))
                    {
                        assign(o, i)
                    }
                    ui.close()
                }
            }
        });
    }
    pub(in crate::desktop::ui) fn process_fill(&mut self) -> bool {
        let Some(i) = self.artwork.filter(|&i| i < 4) else {
            return false;
        };
        self.start_primitive(LAYERS[i].1);
        self.primitive.fill = true;
        self.status = "Fill · choose first corner · Tab for Properties · L to flip".into();
        true
    }
    pub(super) fn placement_layer(&self, o: &mut Primitive) {
        normalize_aperture_face(o);
        if (o.stroke() || o.annotation())
            && let Some(id) = self.drawing_layers.active
            && self
                .state
                .as_ref()
                .and_then(|s| s.pcb.board.drawings.get(id))
                .is_some_and(|l| l.style.visible)
        {
            o.face = Face::Drawing(id);
            return;
        }
        if let Some(i) = self.artwork
            && o.kind == LAYERS[i].1
        {
            assign(o, i)
        }
    }
    pub(super) fn artwork_keys(&mut self, ui: &egui::Ui) {
        let key = |k| ui.input(|i| i.key_pressed(k));
        let shift = ui.input(|i| i.modifiers.shift);
        let layers = self.visible_signals();
        let Some(o) = self.primitive.draft.as_mut() else {
            return;
        };
        if o.kind == Kind::Dimension {
            if self.primitive.placing
                && (key(egui::Key::Plus) || key(egui::Key::Equals) || key(egui::Key::Minus))
            {
                let mut choices = vec![Face::Mechanical];
                if let Some(s) = &self.state {
                    choices.extend(
                        s.pcb
                            .board
                            .drawings
                            .layers
                            .iter()
                            .flat_map(|d| d.sides())
                            .filter(|(_, l)| l.style.visible)
                            .map(|(id, _)| Face::Drawing(id)),
                    );
                }
                choices.extend([Face::TopOverlay, Face::BottomOverlay]);
                let i = choices
                    .iter()
                    .position(|f| *f == o.face)
                    .unwrap_or_default();
                let n = choices.len();
                o.face = choices[(i + if key(egui::Key::Minus) { n - 1 } else { 1 }) % n];
                self.annotation_visible[annotation(o)] = true;
            }
            if key(egui::Key::Space) && o.mark.as_ref().is_none_or(|m| m.form == Form::Linear) {
                o.axis = match (o.axis, shift) {
                    (Axis::Aligned, false) | (Axis::Vertical, true) => Axis::Horizontal,
                    (Axis::Horizontal, false) | (Axis::Aligned, true) => Axis::Vertical,
                    _ => Axis::Aligned,
                }
            }
            self.annotation_visible[2] = true;
            return;
        }
        if !(o.kind == Kind::Text || o.aperture()) {
            return;
        }
        if key(egui::Key::Space) {
            o.rotation = (o.rotation + if shift { 270 } else { 90 }) % 360;
        }
        if o.kind == Kind::Text {
            let (x, y) = (key(egui::Key::X), key(egui::Key::Y));
            let (x, y) = if o.rotation % 180 == 0 {
                (x, y)
            } else {
                (y, x)
            };
            o.mirror_x ^= x;
            o.mirror_y ^= y;
        }
        if o.copper_text() {
            let mut next = None;
            if key(egui::Key::L) {
                next = match o.face {
                    Face::Top => Some(Layer::BottomCopper),
                    Face::Bottom => Some(Layer::TopCopper),
                    _ => None,
                };
            } else if key(egui::Key::Plus) || key(egui::Key::Equals) || key(egui::Key::Minus) {
                let n = layers.len();
                if n > 0 {
                    let i = layers.iter().position(|&l| face(l) == o.face).unwrap_or(0);
                    next = Some(layers[(i + if key(egui::Key::Minus) { n - 1 } else { 1 }) % n]);
                }
            }
            if let Some(l) = next {
                o.mirror_x ^= (o.face == Face::Bottom) != (l == Layer::BottomCopper);
                o.face = face(l);
                self.activate_layer(l);
            }
            return;
        }
        let Some(i) = LAYERS
            .iter()
            .position(|&(_, k, f)| k == o.kind && f == o.face)
        else {
            return;
        };
        if key(egui::Key::L) && i != 6 {
            assign(o, i ^ 1);
            match i ^ 1 {
                0 | 1 => self.mask_visible[i ^ 1] = true,
                2 | 3 => self.paste_visible[(i ^ 1) - 2] = true,
                _ => self.annotation_visible[(i ^ 1) - 4] = true,
            }
        } else if key(egui::Key::Plus) || key(egui::Key::Equals) || key(egui::Key::Minus) {
            let visible = [
                self.mask_visible.as_slice(),
                &self.paste_visible,
                &self.annotation_visible,
            ]
            .concat();
            let (start, n) = if i < 4 { (0, 4) } else { (4, 3) };
            for j in 1..n {
                let next = start + (i - start + if key(egui::Key::Minus) { n - j } else { j }) % n;
                if visible[next] && (self.primitive.placing || LAYERS[next].1 == o.kind) {
                    assign(o, next);
                    break;
                }
            }
        }
    }
}

pub(super) fn settings(ui: &mut egui::Ui, o: &mut Primitive) {
    if o.layers() == 0 {
        ui.horizontal_wrapped(|ui| {
            for (name, face) in [
                ("Mechanical 1", Face::Mechanical),
                ("Top Overlay", Face::TopOverlay),
                ("Bottom Overlay", Face::BottomOverlay),
            ] {
                ui.selectable_value(&mut o.face, face, name);
            }
        });
    } else if let Some(m) = &o.mark {
        ui.strong(format!("Film · {}", m.source_layer));
        if !m.target() && m.film != Film::Drawing {
            ui.colored_label(Color32::YELLOW,"Independent lettering changes process openings. Check coverage before fabrication.");
        }
    }
    if let Some(m) = &mut o.mark {
        if m.target() {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut m.form, Form::Plus, "+");
                ui.selectable_value(&mut m.form, Form::Cross, "×");
            });
            return;
        }
        ui.collapsing("Dimension style", |ui| {
            if m.form == Form::Linear {
                optional(ui, "Extension height", &mut m.extension_height);
                let mut mode = m.text_position_mode.unwrap_or_default();
                ui.horizontal_wrapped(|ui| {
                    ui.label("Text");
                    if ui.selectable_value(&mut mode, 0, "Above").changed()
                        | ui.selectable_value(&mut mode, 1, "Inline").changed()
                    {
                        m.text_position_mode = Some(mode);
                        o.text_position = None;
                    }
                });
            }
            if m.form == Form::Radial {
                optional(ui, "Leader length", &mut m.leader_length)
            }
            if m.form == Form::Leader {
                let mut frame = m.text_frame.unwrap_or_default();
                if ui
                    .add(egui::Slider::new(&mut frame, 0..=3).text("Frame"))
                    .changed()
                {
                    m.text_frame = Some(frame)
                }
            }
            if m.form != Form::Center {
                optional(ui, "Arrow length", &mut m.arrow_length);
                if m.form == Form::Linear || m.form == Form::Leader {
                    optional(ui, "Extension offset", &mut m.extension_offset)
                }
                let mut outward = m.outward.unwrap_or(true);
                if m.form == Form::Linear
                    && ui
                        .checkbox(&mut outward, "Outward arrows")
                        .on_hover_text("Outward  ←——→     Inward  →——←")
                        .changed()
                {
                    m.outward = Some(outward)
                }
                let mut align = m.keep_text_aligned.unwrap_or(m.form != Form::Leader);
                if ui.checkbox(&mut align, "Keep text aligned").changed() {
                    m.keep_text_aligned = Some(align)
                }
                if !align {
                    ui.add(
                        egui::DragValue::new(&mut o.rotation)
                            .range(0..=359)
                            .suffix("°"),
                    );
                }
                optional(ui, "Text stroke", &mut m.text_stroke);
            }
            for (key, v) in [
                ("Prefix", &mut m.prefix),
                ("Suffix", &mut m.suffix),
                ("Override", &mut m.override_value),
                ("Scale", &mut m.scale),
            ] {
                ui.horizontal(|ui| {
                    let mut set = v.is_some();
                    if ui.checkbox(&mut set, key).changed() {
                        *v = set.then(|| {
                            if key == "Scale" {
                                "1".into()
                            } else {
                                String::new()
                            }
                        })
                    }
                    if let Some(s) = v {
                        ui.text_edit_singleline(s);
                    }
                });
            }
            let mut trim = m.suppress_zeroes.unwrap_or(false);
            if ui.checkbox(&mut trim, "Suppress trailing zeroes").changed() {
                m.suppress_zeroes = Some(trim)
            }
            ui.horizontal_wrapped(|ui| {
                for (i, name) in [(0, "No unit"), (1, "Unit"), (2, "(Unit)")] {
                    if ui.selectable_label(m.unit_mode() == i, name).clicked() {
                        m.units_format = Some(i)
                    }
                }
            });
            if let Some(q) = &mut o.text_position {
                length(ui, "Text X", &mut q.x);
                length(ui, "Text Y", &mut q.y)
            }
        });
    }
    if o.mark.as_ref().is_none_or(|m| m.form == Form::Linear) {
        ui.horizontal_wrapped(|ui| {
            for axis in [Axis::Aligned, Axis::Horizontal, Axis::Vertical] {
                ui.selectable_value(&mut o.axis, axis, format!("{axis:?}"));
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        for (u, label) in [
            (Units::Auto, "Auto (mm)"),
            (Units::Mm, "mm"),
            (Units::Mil, "mil"),
            (Units::Inch, "in"),
            (Units::Cm, "cm"),
        ] {
            ui.selectable_value(&mut o.units, u, label);
        }
    });
    let mut precision = o
        .mark
        .as_ref()
        .map_or_else(|| o.precision.unwrap_or(2), |m| m.decimals(o));
    if ui
        .add(egui::Slider::new(&mut precision, 0..=6).text("Decimal places"))
        .changed()
    {
        o.precision = Some(precision);
        if let Some(m) = &mut o.mark {
            m.precision_mode = None;
        }
    }
    if let Some(value) = o.value() {
        ui.strong(value);
    }
    for (i, r) in o.references.iter_mut().enumerate() {
        if let Some(reference) = r
            && ui
                .button(format!(
                    "Detach {} · {} / {}",
                    ["C", "D"][i],
                    &reference.owner.to_string()[..8],
                    reference.feature
                ))
                .clicked()
        {
            *r = None
        }
    }
    if o.text_position.is_some() && ui.button("Center text").clicked() {
        o.text_position = None;
        if let Some(m) = &mut o.mark {
            m.text_position_mode = Some(0)
        }
    }
    ui.small(match o.mark.as_ref().map(|m|m.form){
 Some(Form::Radial) if eda_engine::legend::marks::inside_radial(o)=>"Drag the tip to retarget or move text outside to restore the elbow.",
 Some(Form::Radial)=>"Drag the tip to retarget, elbow to swing or tail to move text.",
 Some(Form::Center)=>"Drag a square to change the center or arm.",
 Some(Form::Leader)=>"Drag the tip, elbow or caption.",
 _=>"Drag either arrow to adjust extension. Drag text to reposition. Squares change references."
 });
}

impl DesktopApp {
    pub(super) fn snap_dimension(
        &self,
        s: &ProjectState,
        v: &View,
        p: &egui::Painter,
        at: &mut Point,
        o: &mut Primitive,
        i: usize,
    ) -> String {
        o.references[i] = None;
        let Some(pos) = p.ctx().input(|input| {
            (!input.modifiers.alt)
                .then(|| input.pointer.hover_pos())
                .flatten()
        }) else {
            return "Free".into();
        };
        let mask = self.pick_mask();
        let mut hidden = std::collections::HashSet::new();
        for owner in &s.pcb.board.primitives {
            let side = usize::from(owner.face == Face::Bottom);
            let shown = match owner.kind {
                Kind::Mask => self.mask_visible[side],
                Kind::Paste => self.paste_visible[side],
                _ if owner.cut() => true,
                _ if owner.layers() == 0 => self.annotation_visible[annotation(owner)],
                _ => owner.layers() & mask != 0,
            };
            if !shown {
                hidden.insert(owner.id);
            }
        }
        for t in &s.pcb.tracks {
            if t.layer.bit() & mask == 0 {
                hidden.insert(t.id);
            }
        }
        for t in &s.pcb.board.fixed_copper {
            if t.layer.bit() & mask == 0 {
                hidden.insert(t.id);
            }
        }
        for t in &s.pcb.board.pours.polygons {
            if t.shelved || t.layer.bit() & mask == 0 {
                hidden.insert(t.id);
            }
        }
        for t in &s.pcb.components {
            if (if t.bottom { 2 } else { 1 }) & mask == 0 {
                hidden.insert(t.id);
            }
        }
        let mut shown = std::collections::HashSet::new();
        for t in eda_engine::geometry::lands(s) {
            if t.layers & mask != 0 {
                shown.insert(t.object_id);
            }
        }
        let mut best = None;
        for (r, q, name) in eda_engine::dimensions::anchors(s) {
            if hidden.contains(&r.owner)
                || matches!(name, "Pad" | "Via") && !shown.contains(&r.owner)
            {
                continue;
            }
            let distance = v.screen(q).distance(pos);
            if distance < 40. {
                p.circle_stroke(v.screen(q), 3., Stroke::new(1., Color32::LIGHT_BLUE));
            }
            if distance <= 10. && best.is_none_or(|(d, _, _, _)| distance < d) {
                best = Some((distance, r, q, name))
            }
        }
        if let Some((_, r, q, name)) = best {
            *at = q;
            o.references[i] = Some(r);
            p.circle_stroke(v.screen(q), 7., Stroke::new(2., Color32::LIGHT_GREEN));
            format!(
                "{name} · {} / {} · Alt for free",
                &r.owner.to_string()[..8],
                r.feature
            )
        } else {
            "Free".into()
        }
    }
}
fn text_size(o: &Primitive) -> (i64, i64) {
    if let Some(c) = &o.caption {
        use eda_model::schematic::TextAnchor::*;
        let (w, h) = eda_engine::legend::lettering::size(o);
        let x = match c.horizontal {
            Start => w,
            Center => w / 2.,
            End => -w,
        };
        let y = match c.vertical {
            Start => -h,
            Center => h / 2. + 0.045 * o.height as f64,
            End => h,
        };
        return (x.round() as i64, y.round() as i64);
    }
    let w = if o.text_width > 0 {
        o.text_width - o.width
    } else {
        ((o.height - o.width) as f64 * (o.text.len() as f64 - 1.25 / 6.)).round() as i64
    };
    (w, o.height - o.width)
}
fn local_turn(mut p: Point, angle: f64, mirror: bool) -> Point {
    if mirror {
        p.x = -p.x;
    }
    let q = eda_engine::geometry::P::from(p).around(Point::default().into(), angle);
    Point::new(q.x.round() as i64, q.y.round() as i64)
}
pub(super) fn size_handles(o: &Primitive) -> Vec<Point> {
    let a = o.points[0];
    let (w, h) = if o.aperture() {
        (o.width / 2, o.height / 2)
    } else {
        text_size(o)
    };
    let mut out = vec![a];
    for (x, y) in [(w, 0), (0, h), (w, h)] {
        let d = local_turn(
            Point::new(x, if o.mirror_y { -y } else { y }),
            eda_engine::legend::lettering::rotation(o),
            o.mirror_x,
        );
        out.push(Point::new(a.x + d.x, a.y + d.y))
    }
    out
}
pub(super) fn resize(o: &mut Primitive, i: usize, at: Point) {
    let a = o.points[0];
    let d = local_turn(
        Point::new(at.x - a.x, at.y - a.y),
        -eda_engine::legend::lettering::rotation(o),
        false,
    );
    if o.aperture() {
        if i != 2 {
            o.width = 2 * d.x.abs()
        }
        if i != 1 {
            o.height = 2 * d.y.abs()
        }
    } else if o.caption.is_some() {
        let (x, y) = text_size(o);
        let (w, _) = eda_engine::legend::lettering::size(o);
        let sx = if i == 2 {
            1.
        } else {
            d.x.abs() as f64 / x.abs().max(1) as f64
        };
        o.text_width = o.width + (w * sx).round() as i64;
        if i != 1 {
            o.height = (o.height as f64 * d.y.abs() as f64 / y.abs().max(1) as f64).round() as i64;
        }
    } else {
        let (w, _) = text_size(o);
        o.text_width = o.width + if i == 2 { w } else { d.x.abs() };
        if i != 1 {
            o.height = d.y.abs() + o.width
        }
    }
}
pub(super) fn text_handle(o: &Primitive) -> Point {
    o.text_position.unwrap_or_else(|| {
        let marks = eda_engine::legend::marks(o);
        marks
            .get(7)
            .map(|s| Point::new(s.from.x.round() as i64, s.from.y.round() as i64))
            .unwrap_or(o.points[2])
    })
}

#[test]
fn artwork_handles_follow_local_axes_and_side() {
    let mut o = Primitive {
        kind: Kind::Text,
        face: Face::TopOverlay,
        text: "NJ 24".into(),
        points: vec![Point::new(20, 10)],
        rotation: 90,
        width: 5,
        height: 65,
        ..Default::default()
    };
    let a = handles(&o);
    assign(&mut o, 5);
    assert!(o.mirror_x);
    assert!(handles(&o)[1].y < 10 && a[1].y > 10);
    assign(&mut o, 4);
    assert_eq!(handles(&o), a);
    resize(&mut o, 1, Point::new(20, 210));
    assert_eq!((o.text_width, o.height), (205, 65));
    resize(&mut o, 2, Point::new(-80, 10));
    assert_eq!((o.text_width, o.height), (205, 105));
    resize(&mut o, 3, Point::new(-90, 250));
    assert_eq!((o.text_width, o.height), (245, 115));
    let mut o = Primitive {
        kind: Kind::Mask,
        face: Face::Top,
        points: o.points,
        rotation: 90,
        width: 40,
        height: 20,
        ..Default::default()
    };
    resize(&mut o, 3, Point::new(-20, 35));
    assert_eq!(o.dimensions(), (80, 50));
    assign(&mut o, 3);
    assert_eq!((o.face, o.kind), (Face::Bottom, Kind::Paste));
}

#[test]
fn opening_shortcuts_from_inner_layers_use_top_process_face() {
    for kind in [Kind::Paste, Kind::Mask] {
        let mut item = Primitive {
            kind,
            face: Face::Inner(1),
            ..Default::default()
        };
        normalize_aperture_face(&mut item);
        assert_eq!(item.face, Face::Top);
        assert!(
            LAYERS
                .iter()
                .any(|&(_, k, f)| item.kind == k && item.face == f)
        );
    }
}

#[test]
fn caption_handles_scale_each_axis_in_the_plotted_frame() {
    use eda_model::{captions::Caption, schematic::TextAnchor::*};
    let mut p = Primitive {
        kind: Kind::Text,
        face: Face::BottomOverlay,
        text: "Test".into(),
        points: vec![Point::new(0, 0)],
        rotation: 270,
        mirror_x: true,
        width: 100,
        height: 1000,
        caption: Some(Box::new(Caption {
            horizontal: Center,
            vertical: Center,
            upright: true,
            display: Ok("Test".into()),
            ..Default::default()
        })),
        ..Default::default()
    };
    let handles = size_handles(&p);
    assert!(handles[1].y < 0 && handles[2].x < 0);
    resize(&mut p, 1, Point::new(0, -600));
    assert_eq!(p.height, 1000);
    assert_eq!(size_handles(&p)[1].y, -600);
    let w = p.text_width;
    resize(&mut p, 2, Point::new(-1090, 0));
    assert_eq!(p.text_width, w);
    assert_eq!(p.height, 2000);
    let z = Point::new(-545, -850);
    resize(&mut p, 3, z);
    assert_eq!(size_handles(&p)[3], z);
}
