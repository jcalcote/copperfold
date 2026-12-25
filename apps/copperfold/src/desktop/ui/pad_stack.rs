//! Shared pad stack preview. PCB inspection uses the placed transform, while
//! definition edits and their numeric dimensions stay in footprint coordinates.
pub(super) mod custom;
use super::*;
use eda_engine::{
    geometry::{self, P, Shape},
    library::authoring::{length, mm},
};
use eda_model::{FootprintPad, schematic::PlatedSlot};

pub(super) fn layer(p: &FootprintPad, bottom: bool) -> &'static str {
    if p.layer_mask == 3 {
        "Multi-Layer"
    } else if (p.layer_mask == 1) ^ bottom {
        "Top Layer"
    } else {
        "Bottom Layer"
    }
}

/// Invalid entries are part of the undoable editor draft. A bad diameter
/// must never exchange a slot's long and short axes or convert it to SMT.
#[derive(Clone, Default, PartialEq)]
pub(super) struct Edits {
    invalid: std::collections::BTreeMap<(Id, &'static str), String>,
    pub(super) mask_corners: std::collections::BTreeMap<Id, [Point; 2]>,
    holes: std::collections::BTreeMap<Id, [i64; 2]>,
    windows: std::collections::BTreeMap<Id, eda_model::schematic::ProcessWindow>,
}
impl Edits {
    pub(super) fn discard(&mut self, id: Id) {
        self.windows.remove(&id);
        self.holes.remove(&id);
        self.mask_corners.remove(&id);
        self.invalid.retain(|k, _| k.0 != id);
    }
    pub(super) fn problem(&self) -> Option<Id> {
        self.holes
            .keys()
            .next()
            .copied()
            .or_else(|| self.windows.keys().next().copied())
            .or_else(|| self.mask_corners.keys().next().copied())
            .or_else(|| self.invalid.keys().next().map(|k| k.0))
    }
    pub(super) fn update_window(
        &mut self,
        id: Id,
        original: &mut eda_model::schematic::ProcessWindow,
        draft: eda_model::schematic::ProcessWindow,
    ) {
        if draft.valid() && !self.invalid.keys().any(|k| k.0 == id) {
            *original = draft;
            self.windows.remove(&id);
        } else {
            self.windows.insert(id, draft);
        }
    }
    pub(super) fn windows(&mut self, ui: &mut egui::Ui, fp: &mut eda_model::Footprint) {
        for (i, w) in fp.process_windows.iter_mut().enumerate() {
            // Source window order is immutable. Keys live only in this undoable draft.
            let id = Id::from_u128(fp.id.as_u128() ^ (i as u128 + 1));
            let label = match (w.paste, w.mask) {
                (true, true) => "Paste + Solder Mask",
                (true, false) => "Paste",
                _ => "Solder Mask",
            };
            ui.push_id(id,|ui|{
                ui.collapsing(format!("Top {label} · Independent window {}",i+1),|ui|{
                    let mut draft=self.windows.get(&id).unwrap_or(w).clone();
                    ui.horizontal_wrapped(|ui|{
                        self.field(ui,id,"X",&mut draft.position.x);
                        self.field(ui,id,"Y",&mut draft.position.y);
                        self.field(ui,id,"Width",&mut draft.width);
                        self.field(ui,id,"Height",&mut draft.height);
                        self.field(ui,id,"Radius",&mut draft.radius);
 let mut angle=draft.rotation.micro() as u32;
 if self.angle(ui,id,"Rotation",&mut angle){draft.rotation=eda_model::Angle::from_micro(angle as i32);}
                        if ui.button("Rotate 90°").clicked(){
                            std::mem::swap(&mut draft.width,&mut draft.height);
                            draft.position=geometry::rotate(draft.position,90,false);
                        }
                    });
                    self.update_window(id,w,draft);
                    if self.windows.contains_key(&id){
                        ui.colored_label(Color32::ORANGE,"Enter positive dimensions and a radius up to half the smaller dimension.");
                        if ui.button("Discard invalid entries").clicked(){self.discard(id);}
                    }
                });
            });
        }
    }
    fn value(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        label: &'static str,
        value: &mut f64,
        angle: bool,
    ) -> egui::Response {
        let key = (id, label);
        let result = std::cell::RefCell::new(None);
        let mut widget = egui::DragValue::new(value)
            .speed(if angle { 0.1 } else { 0.01 })
            .update_while_editing(false)
            .min_decimals(3)
            .max_decimals(6)
            .suffix(if angle { "°" } else { " mm" })
            .custom_parser(|s| {
                let n = s
                    .trim()
                    .replace('−', "-")
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && (angle || v.abs() <= 1000.));
                result.replace(Some(n.is_none().then(|| s.to_owned())));
                n
            });
        if !angle {
            widget = widget.range(-1000.0..=1000.);
        }
        if let Some(raw) = self.invalid.get(&key) {
            widget = widget.custom_formatter(|_, _| raw.clone());
        }
        let response = ui.add(widget);
        match result.into_inner() {
            Some(Some(raw)) => {
                self.invalid.insert(key, raw);
            }
            Some(None) => {
                self.invalid.remove(&key);
            }
            None if response.changed() => {
                self.invalid.remove(&key);
            }
            _ => {}
        }
        if self.invalid.contains_key(&key) {
            ui.colored_label(
                Color32::ORANGE,
                if angle {
                    "Enter a finite angle."
                } else {
                    "Enter a number within ±1000 mm."
                },
            );
        }
        response
    }
    fn angle(&mut self, ui: &mut egui::Ui, id: Id, label: &'static str, n: &mut u32) -> bool {
        let mut v = *n as f64 / 1e6;
        if self.value(ui, id, label, &mut v, true).changed() {
            *n = (v.rem_euclid(360.) * 1e6).round() as u32 % 360_000_000;
            return true;
        }
        false
    }
    fn field(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        label: &'static str,
        n: &mut i64,
    ) -> egui::Response {
        ui.label(label);
        let mut v = length(*n);
        let r = self.value(ui, id, label, &mut v, false);
        if r.changed() {
            *n = mm(v);
        }
        r
    }
    pub(super) fn hole(
        &mut self,
        p: &mut FootprintPad,
        slot: Option<&mut PlatedSlot>,
        [diameter, n]: [i64; 2],
    ) -> bool {
        if diameter <= 0 || slot.is_some() && n <= diameter {
            self.holes.insert(p.id, [diameter, n]);
            return false;
        }
        self.holes.remove(&p.id);
        p.drill = diameter;
        if let Some(slot) = slot {
            (slot.width, slot.height) = if slot.height > slot.width {
                (diameter, n)
            } else {
                (n, diameter)
            };
        }
        true
    }
}

pub(super) fn preview(
    ui: &mut egui::Ui,
    p: &FootprintPad,
    slot: Option<&PlatedSlot>,
    rotation: impl Into<eda_model::Angle> + Copy,
    bottom: bool,
) {
    let origin = Point::default().into();
    let land = geometry::placed_land(p, origin, rotation, bottom);
    let bore = geometry::placed_bore(p, slot, origin, rotation, bottom);
    let (lo, hi) = land.bounds();
    let (l, h) = bore.bounds();
    let (rect, painter) =
        ui.allocate_painter(Vec2::new(ui.available_width(), 105.), Sense::hover());
    let rect = rect.rect;
    painter.rect_filled(rect, 3., Color32::from_rgb(20, 30, 37));
    let (x, y) = (
        lo.x.abs().max(hi.x.abs()).max(l.x.abs()).max(h.x.abs()),
        lo.y.abs().max(hi.y.abs()).max(l.y.abs()).max(h.y.abs()),
    );
    let k = 0.43 * (rect.width() / x.max(1.) as f32).min(rect.height() / y.max(1.) as f32);
    let at = |p: P| rect.center() + Vec2::new(p.x as f32, -p.y as f32) * k;
    if p.width > 0 && p.height > 0 {
        paint(
            &painter,
            land,
            at,
            Color32::from_rgb(220, 146, 62),
            Stroke::NONE,
        );
    }
    if p.drill > 0 {
        paint(
            &painter,
            bore,
            at,
            Color32::BLACK,
            Stroke::new(1., Color32::WHITE),
        );
    }
    for d in [Vec2::X, Vec2::Y] {
        painter.line_segment(
            [rect.center() - d * 6., rect.center() + d * 6.],
            (1., Color32::LIGHT_BLUE),
        );
    }
    if p.width <= 0 || p.height <= 0 {
        ui.colored_label(Color32::ORANGE, "Width and height must be positive.");
    } else if p.drill < 0
        || slot
            .is_some_and(|s| s.width.max(s.height) <= p.drill || s.width.min(s.height) != p.drill)
    {
        ui.colored_label(
            Color32::ORANGE,
            "Use a positive hole diameter smaller than the slot length.",
        );
    } else if p.drill > 0 {
        let ring = land.annulus(bore) * 0.00000254;
        if ring <= 1e-10 {
            ui.colored_label(
                Color32::ORANGE,
                "No annular ring. Reduce the copper offset, diameter or slot length.",
            );
        } else {
            ui.small(format!("Minimum annular ring {ring:.5} mm"));
        }
    }
}
pub(super) fn paint(
    painter: &egui::Painter,
    shape: Shape,
    at: impl Fn(P) -> Pos2,
    fill: Color32,
    stroke: Stroke,
) {
    let mut path = shape.outline(16).into_iter().map(at).collect::<Vec<_>>();
    path.dedup();
    if path.len() >= 3 {
        painter.add(egui::Shape::convex_polygon(path, fill, stroke));
    }
}
pub(super) fn process(ui: &mut egui::Ui, p: &FootprintPad) {
    if let Some(f) = p.frame.function {
        ui.small(format!("Gerber X2 · {f:?} pad (source)"));
    }
    if p.footprint_only {
        ui.small("Physical pad only · no schematic terminal");
    }
    let expansion =
        |v: Option<i64>| v.map_or("rule".to_string(), |n| format!("{:.5} mm", length(n)));
    if p.custom.is_some() {
        use eda_model::schematic::Aperture;
        for (name, a, v) in [
            ("Solder Mask", p.process.map(|w| w.mask), p.mask_expansion),
            ("Paste Mask", p.process.map(|w| w.paste), p.paste_expansion),
        ] {
            ui.small(format!(
                "{name} · {}",
                if a == Some(Aperture::Closed) {
                    "Closed".to_string()
                } else {
                    format!("Calculated · {}", expansion(v))
                }
            ));
        }
        return;
    }
    ui.small(format!(
        "Solder Mask · {}    Paste Mask · {}",
        expansion(p.mask_expansion),
        if p.drill > 0 && p.process.is_none() {
            "Closed".into()
        } else {
            expansion(p.paste_expansion)
        }
    ));
    if let Some(w) = p.process {
        ui.small(format!("Mask {:?}    Paste {:?}", w.mask, w.paste));
    }
}

pub(super) fn properties(
    ui: &mut egui::Ui,
    fp: &mut eda_model::Footprint,
    index: usize,
    edits: &mut Edits,
) {
    let Some(p) = fp.pads.get_mut(index) else {
        return;
    };
    let old = p.clone();
    let slots = &mut fp.details.slots;
    ui.strong(format!("Pad Properties · {} · Pad {}", fp.name, p.number));
    ui.horizontal_wrapped(|ui| {
        ui.label(format!("{}  ·  Local", layer(p, false)));
        edits.field(ui, p.id, "X", &mut p.position.x);
        edits.field(ui, p.id, "Y", &mut p.position.y);
        ui.label("Rotation");
        let old = p.frame.angle(0, false);
        if edits.angle(ui, p.id, "Rotation", &mut p.frame.rotation) {
            let a = p
                .thermal_angle
                .as_deref()
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(if p.shape == eda_model::PadShape::Circle {
                    45.
                } else {
                    0.
                });
            p.thermal_angle = Some(
                (a - old + p.frame.angle(0, false))
                    .rem_euclid(360.)
                    .to_string(),
            );
        }
    });
    if p.custom.is_none() {
        ui.strong("Pad Stack");
    }
    if p.custom.is_some() {
        ui.small("Anchor dimensions in local axes");
    } else {
        preview(ui, p, slots.iter().find(|s| s.pad == p.id), 0, false);
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(format!(
            "{} · {:?}",
            if p.custom.is_some() {
                "Anchor"
            } else {
                "Copper"
            },
            p.shape
        ));
        edits.field(ui, p.id, "Width", &mut p.width);
        if p.shape == eda_model::PadShape::Circle {
            p.height = p.width;
        } else {
            edits.field(ui, p.id, "Height", &mut p.height);
        }
        if let Some(r) = p.corner_radius.as_mut() {
            edits.field(ui, p.id, "Radius", r);
        }
    });
    if p.custom.is_some() {
        custom::process_controls(ui, p, edits);
        if edits.problem() == Some(p.id) && ui.button("Discard invalid entries").clicked() {
            edits.discard(p.id);
        }
        eda_engine::custom_land::reposition(fp, &old);
        if let Err(e) = eda_engine::custom_land::validate(fp) {
            ui.colored_label(Color32::ORANGE, e.to_string());
        }
        return;
    }
    let plated = p.layer_mask == 3 && p.drill != 0;
    ui.strong(if plated {
        "Hole · Plated"
    } else {
        "Hole · Surface mount"
    });
    ui.add_enabled_ui(plated, |ui| {
        ui.horizontal_wrapped(|ui| {
            let mut slotted = slots.iter().any(|s| s.pad == p.id);
            if ui.checkbox(&mut slotted, "Slot").changed() {
                edits.invalid.remove(&(p.id, "Length"));
                edits.invalid.remove(&(p.id, "Hole Rotation"));
                p.frame.hole_rotation = 0;
                if slotted {
                    slots.push(PlatedSlot {
                        pad: p.id,
                        width: p.drill + (p.width - p.drill) / 2,
                        height: p.drill,
                    });
                } else {
                    slots.retain(|s| s.pad != p.id);
                }
            }
            let slot = slots.iter_mut().find(|s| s.pad == p.id);
            let mut dims = edits.holes.get(&p.id).copied().unwrap_or([
                p.drill,
                slot.as_ref().map_or(p.drill, |s| s.width.max(s.height)),
            ]);
            edits.field(ui, p.id, "Diameter", &mut dims[0]);
            let vertical = slot.as_ref().is_some_and(|s| s.height > s.width);
            let mut t =
                (p.frame.hole_rotation + if vertical { 90_000_000 } else { 0 }) % 360_000_000;
            ui.add_enabled_ui(slotted, |ui| {
                edits.field(ui, p.id, "Length", &mut dims[1]);
                ui.label("Rotation");
                if edits.angle(ui, p.id, "Hole Rotation", &mut t) {
                    p.frame.hole_rotation =
                        (t + if vertical { 270_000_000 } else { 0 }) % 360_000_000;
                }
            });
            if plated && !edits.hole(p, slot, dims) {
                ui.colored_label(
                    Color32::ORANGE,
                    if dims[0] <= 0 {
                        "Enter a positive diameter."
                    } else {
                        "Length must exceed diameter."
                    },
                );
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Copper Offset");
            edits.field(ui, p.id, "Offset X", &mut p.frame.offset.x);
            edits.field(ui, p.id, "Offset Y", &mut p.frame.offset.y);
            ui.small("Pad axes · +Y up");
        });
    });
    if edits.problem() == Some(p.id) && ui.button("Discard invalid entries").clicked() {
        edits.discard(p.id);
    }
    process(ui, p);
}

pub(super) fn participation(
    ui: &mut egui::Ui,
    c: &eda_model::BoardComponent,
    opts: Option<&eda_model::schematic::PartOptions>,
) {
    let Some(h) = c.assembly_flags() else {
        return;
    };
    ui.strong(format!("PCB · {}", c.designator));
    ui.small(format!(
        "BOM {} · Positions {} · {}",
        if h.exclude_from_bom { "no" } else { "yes" },
        if h.exclude_from_pos_files {
            "no"
        } else {
            "yes"
        },
        if h.dnp { "Not Fitted" } else { "Fitted" }
    ));
    if let Some(o) = opts {
        if o.schematic_only {
            ui.colored_label(
                Color32::ORANGE,
                "Already placed. Review removal in ECO before changing the board.",
            );
        }
        if o.assembly_flags() != *h {
            ui.colored_label(
                Color32::ORANGE,
                "Schematic and PCB assembly choices differ. Review changes in Update PCB Document.",
            );
        }
    } else {
        ui.small("Board only · no linked schematic purchase");
    }
}
fn film_rows(
    ui: &mut egui::Ui,
    mask: [bool; 2],
    paste: [bool; 2],
    solder: [Option<i64>; 2],
    stencil: Option<i64>,
) {
    for (name, mut enabled, margin) in [
        ("Top Paste", paste[0], stencil),
        ("Bottom Paste", paste[1], stencil),
        ("Top Solder Mask", mask[0], solder[0]),
        ("Bottom Solder Mask", mask[1], solder[1]),
    ] {
        let expansion = margin.map_or_else(
            || "Rule expansion".into(),
            |v| format!("{:+.5} mm", length(v)),
        );
        let label = format!("{name} · {}", if enabled { &expansion } else { "Closed" });
        ui.add_enabled(false, egui::Checkbox::new(&mut enabled, label));
    }
}
pub(super) fn placed_films(
    ui: &mut egui::Ui,
    pad: &eda_model::PcbPad,
    p: &FootprintPad,
    bottom: bool,
) {
    use eda_model::schematic::Aperture;
    let mut mask = [false; 2];
    let mut paste = [false; 2];
    let mut margin = [None; 2];
    for side in 0..2 {
        let i = side ^ usize::from(bottom);
        let copper = p.layer_mask & (1 << i) != 0;
        mask[side] = copper
            && p.mask_side.is_none_or(|b| usize::from(b) == i)
            && p.process.is_none_or(|a| a.mask != Aperture::Closed)
            && pad.faces.as_ref().is_none_or(|f| !f.tented[i]);
        paste[side] = copper
            && (p.drill == 0 || i == 0)
            && p.process
                .map_or(p.drill == 0, |a| a.paste != Aperture::Closed)
            && pad.faces.as_ref().is_none_or(|f| !f.no_paste);
        margin[side] = pad
            .faces
            .as_ref()
            .map_or(pad.mask_expansion, |f| f.solder[i]);
    }
    ui.small("Read-only · select the PCB pad to edit expansion");
    film_rows(ui, mask, paste, margin, pad.paste_expansion);
}
pub(super) fn free_hole(ui: &mut egui::Ui, h: &eda_model::pcb::MountingHole) {
    ui.strong(format!(
        "Free hole · X {:.5} Y {:.5} mm",
        length(h.position.x),
        length(h.position.y)
    ));
    ui.label(format!(
        "Multi-Layer · No copper · Round Ø {:.5} mm · Nonplated",
        length(h.diameter)
    ));
    film_rows(ui, h.mask_open, [false; 2], [None; 2], None);
    ui.small("Read-only · edit in Design → Mounting Holes…");
}
pub(super) fn nonconductive(
    ui: &mut egui::Ui,
    c: &eda_model::BoardComponent,
    fp: &eda_model::Footprint,
) {
    let at = |p| {
        let delta = geometry::rotate(p, c.rotation, c.bottom);
        format!(
            "X {:.5} Y {:.5} mm",
            length(c.position.x + delta.x),
            length(c.position.y + delta.y)
        )
    };
    ui.strong(format!(
        "{} · {} · {}°",
        c.designator,
        if c.bottom { "Bottom" } else { "Top" },
        c.rotation
    ));
    ui.small(
        "Read-only · protected footprint. Edit the source library and reimport to change geometry.",
    );
    for (index, h) in fp.holes.iter().enumerate() {
        ui.push_id(index, |ui| {
            ui.label(format!(
                "Hole {} · Multi-Layer · {}",
                index + 1,
                at(h.position)
            ));
            ui.label("Copper · None");
            ui.label(format!(
                "Hole · Round Ø {:.5} mm · Nonplated",
                length(h.diameter)
            ));
            let mut films = h.films.clone();
            if c.bottom {
                films.mask.reverse();
                films.paste.reverse();
            }
            film_rows(
                ui,
                films.mask,
                films.paste,
                [h.mask_expansion; 2],
                films.paste_expansion,
            );
            if let Some(mut flags) = films.source_tenting {
                if c.bottom {
                    flags.reverse();
                }
                let [a, b] = flags.map(|v| match v {
                    None => "none",
                    Some(true) => "yes",
                    Some(false) => "no",
                });
                ui.small(format!(
                    "Source tenting · Top {a} · Bottom {b} · mask layers control openings"
                ));
            }
            if films.paste.contains(&true) {
                ui.colored_label(Color32::ORANGE, "Stencil over nonplated drill");
            }
        });
    }
    for w in &fp.process_windows {
        let angle = c.rotation + w.rotation.reflected(c.bottom);
        ui.label(format!(
            "{}{} window · {:.5} × {:.5} mm · {angle}° · {}",
            if w.paste { "Paste" } else { "" },
            if w.mask { " Mask" } else { "" },
            length(w.width),
            length(w.height),
            at(w.position)
        ));
    }
}
