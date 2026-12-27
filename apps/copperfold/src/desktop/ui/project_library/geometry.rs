use super::*;
use crate::desktop::ui::primitive::segment_distance;
use eda_model::{PadShape, schematic::SymbolStroke};

pub(super) struct Primitive<'a> {
    string: Option<&'a eda_model::primitive::Primitive>,
    stack: Option<(
        eda_engine::geometry::Shape,
        Option<eda_engine::geometry::Shape>,
    )>,
    pub(super) kind: &'static str,
    pub(super) layer: String,
    pub(super) name: String,
    pub(super) points: &'a [Point],
    pub(super) size: (i64, i64),
    radius: i64,
    drill: (i64, i64),
    filled: bool,
    record: String,
}
pub(super) fn xy(p: Point) -> String {
    format!("{:.5}, {:.5}", lib::length(p.x), lib::length(p.y))
}
fn primitive<'a>(
    kind: &'static str,
    layer: &str,
    points: &'a [Point],
    record: String,
) -> Primitive<'a> {
    Primitive {
        string: None,
        stack: None,
        kind,
        layer: layer.into(),
        name: String::new(),
        points,
        size: (0, 0),
        radius: 0,
        drill: (0, 0),
        filled: false,
        record,
    }
}
pub(super) fn count(f: &Footprint) -> (usize, usize) {
    let d = &f.details;
    (
        f.pads.len(),
        f.pads.len()
            + f.holes.len()
            + d.captions.len()
            + f.legend.len()
            + f.process_windows.len()
            + f.keepouts.len()
            + f.paste_artwork.len()
            + f.mask_artwork.len()
            + d.drawings.len()
            + d.top_legend.len()
            + d.copper.len()
            + usize::from(!d.assembly.is_empty())
            + usize::from(!d.courtyard.is_empty()),
    )
}
pub(super) fn items(s: &ProjectState, id: Id, pcb: bool) -> Vec<Primitive<'_>> {
    use std::slice::from_ref;
    if !pcb {
        let Some(sym) = s.symbols.symbols.iter().find(|x| x.id == id) else {
            return vec![];
        };
        return sym
            .pins
            .iter()
            .map(|p| {
                let mut item = primitive(
                    "Pin",
                    "",
                    from_ref(&p.position),
                    format!(
                        "Required {} · Shared {}\nHidden net {} · Pin ID {}",
                        p.required,
                        p.shared,
                        p.hidden_net.as_deref().unwrap_or("not assigned"),
                        p.id
                    ),
                );
                item.name = p.number.clone();
                item.layer = p.name.clone();
                item.record = format!(
                    "{:?} · {} · Pads {}\n{}",
                    p.electrical_type,
                    if p.hidden { "Hidden" } else { "Visible" },
                    p.pad_numbers().cloned().collect::<Vec<_>>().join(", "),
                    item.record
                );
                item
            })
            .collect();
    }
    let Some(f) = s.footprints.footprints.iter().find(|x| x.id == id) else {
        return vec![];
    };
    let d = &f.details;
    let mut result = Vec::new();
    for p in &f.pads {
        let mut item = primitive(
            "Pad",
            match p.layer_mask {
                1 => "Top",
                2 => "Bottom",
                3 => "Multi-Layer",
                _ => "See layer mask",
            },
            from_ref(&p.position),
            format!(
                "Shape {:?} · Layer mask {:#x}\nFootprint only {} · Pad ID {}",
                p.shape, p.layer_mask, p.footprint_only, p.id
            ),
        );
        for (name, value) in [
            ("Clearance", p.clearance),
            ("Thermal width", p.zone_rules.width),
            ("Thermal gap", p.zone_rules.gap),
            ("Mask expansion", p.mask_expansion),
            ("Paste expansion", p.paste_expansion),
        ] {
            if let Some(n) = value {
                item.record
                    .push_str(&format!("\n{name} {:.5} mm", lib::length(n)));
            }
        }
        if let Some(n) = p.package_um {
            item.record
                .push_str(&format!("\nPackage length {:.3} mm", n as f64 / 1000.));
        }
        for (key, v) in &p.zone_rules.teardrops {
            item.record
                .push_str(&format!("\nSource teardrop {key} {v}"));
        }
        if let Some(n) = p.zone_connect {
            item.record.push_str(&format!("\nZone connection code {n}"));
        }
        if let Some(angle) = &p.thermal_angle {
            item.record.push_str(&format!("\nThermal angle {angle}°"));
        }
        if let Some(process) = p.process {
            use eda_model::schematic::Aperture;
            for (name, value) in [("Mask", process.mask), ("Paste", process.paste)] {
                let value = match value {
                    Aperture::Land => "Land".into(),
                    Aperture::Closed => "Closed".into(),
                    Aperture::Window {
                        width,
                        height,
                        radius,
                    } => format!(
                        "{:.5} × {:.5} mm, radius {:.5} mm",
                        lib::length(width),
                        lib::length(height),
                        lib::length(radius)
                    ),
                };
                item.record.push_str(&format!("\n{name} · {value}"));
            }
        }
        for sym in &s.symbols.symbols {
            if sym
                .import
                .as_ref()
                .is_some_and(|o| o.footprint_id == id || o.alternate_footprint_ids.contains(&id))
            {
                for pin in &sym.pins {
                    if !p.footprint_only && pin.pad_numbers().any(|n| n == &p.number) {
                        item.record
                            .push_str(&format!("\n{} · Pin {} {}", sym.name, pin.number, pin.name));
                    }
                }
            }
        }
        item.size = (p.width, p.height);
        item.radius = match p.shape {
            PadShape::Rectangle => 0,
            PadShape::RoundedRectangle => p.corner_radius.unwrap_or(p.width.min(p.height) / 4),
            _ => p.width.min(p.height) / 2,
        };
        item.drill = (p.drill, p.drill);
        if let Some(slot) = d.slots.iter().find(|x| x.pad == p.id) {
            item.drill = (slot.width, slot.height);
        }
        let shape = eda_engine::geometry::placed_land(p, p.position.into(), 0, false);
        let slot = d.slots.iter().find(|s| s.pad == p.id);
        item.stack = Some((
            shape,
            (p.drill > 0)
                .then(|| eda_engine::geometry::placed_bore(p, slot, p.position.into(), 0, false)),
        ));
        item.record.push_str(&format!(
            "\nRotation {:.6}° · Copper Offset {} mm",
            p.frame.angle(0, false),
            xy(p.frame.offset)
        ));
        item.name = p.number.clone();
        result.push(item);
    }
    for h in &f.holes {
        let mut item = primitive("Hole", "Non-plated", from_ref(&h.position), String::new());
        for (label, n) in [
            ("Clearance", h.clearance),
            ("Mask expansion", h.mask_expansion),
            ("Paste expansion", h.films.paste_expansion),
        ] {
            if let Some(n) = n {
                item.record
                    .push_str(&format!("{label} {:.5} mm\n", lib::length(n)));
            }
        }
        for (i, side) in ["Front", "Back"].into_iter().enumerate() {
            let status = |yes| if yes { "Open" } else { "Closed" };
            item.record.push_str(&format!(
                "{side} · Mask {} · Paste {}\n",
                status(h.films.mask[i]),
                status(h.films.paste[i])
            ));
        }
        item.size = (h.diameter, h.diameter);
        item.radius = h.diameter / 2;
        result.push(item);
    }
    for p in &d.captions {
        let Some(c) = &p.caption else { continue };
        let mut item = primitive(
            "String",
            &eda_model::captions::layer(p.face, false),
            &p.points,
            format!(
                "{} · {}° · Height {:.5} mm · Stroke {:.5} mm\nKiCad · {}",
                if c.hidden { "Hidden" } else { "Visible" },
                p.rotation,
                lib::length(p.height),
                lib::length(p.width),
                p.text
            ),
        );
        item.name = if c.field.is_empty() {
            p.text.clone()
        } else {
            c.field.clone()
        };
        item.string = Some(p);
        result.push(item);
    }
    for l in &f.legend {
        let mut item = primitive(
            "Line",
            if l.bottom {
                "Bottom Overlay"
            } else {
                "Top Overlay"
            },
            &l.vertices,
            format!("Line ID {}", l.id),
        );
        item.size.0 = l.width;
        result.push(item);
    }
    for w in &f.process_windows {
        let mut item = primitive(
            "Window",
            match (w.mask, w.paste) {
                (true, true) => "Mask + Paste",
                (true, false) => "Mask",
                _ => "Paste",
            },
            from_ref(&w.position),
            String::new(),
        );
        item.size = (w.width, w.height);
        item.radius = w.radius;
        result.push(item);
    }
    for k in &f.keepouts {
        result.push(primitive(
            "Keepout",
            &format!("Layers {:#x}", k.layers),
            &k.polygon,
            format!(
                "Tracks {} · Vias {} · Pads {} · Pours {} · Footprints {}",
                k.tracks, k.vias, k.pads, k.pours, k.footprints
            ),
        ));
    }
    for (kind, layer, art) in [
        ("Mask", "Top Solder", &f.mask_artwork),
        ("Paste", "Top Paste", &f.paste_artwork),
        ("Overlay", "Top Overlay", &d.top_legend),
    ] {
        for l in art {
            let mut item = primitive(kind, layer, &l.vertices, format!("Graphic ID {}", l.id));
            item.size.0 = l.width;
            item.filled = l.filled;
            result.push(item);
        }
    }
    for c in &d.copper {
        let mut item = primitive(
            "Copper",
            "Top",
            &c.outline.vertices,
            format!("Copper ID {}", c.outline.id),
        );
        item.filled = c.outline.filled;
        item.size.0 = c.outline.width;
        if let Some(p) = f.pads.iter().find(|p| Some(p.id) == c.pad) {
            item.name = p.number.clone();
        }
        result.push(item);
    }
    for l in &d.drawings {
        let mut item = primitive(
            "Drawing",
            &l.layer,
            &l.points,
            format!(
                "Rotation {}° · Text {} · Height {:.5} mm",
                l.rotation,
                l.text.as_deref().unwrap_or("—"),
                lib::length(l.height)
            ),
        );
        item.filled = l.filled;
        item.size.0 = l.width;
        result.push(item);
    }
    for (kind, path) in [("Courtyard", &d.courtyard), ("Assembly", &d.assembly)] {
        if !path.is_empty() {
            result.push(primitive(kind, "", &path[..], String::new()));
        }
    }
    result
}
impl Primitive<'_> {
    fn row(&self, key: usize) -> Row<usize> {
        let pos = self.points.first().copied().map(xy).unwrap_or_default();
        let cells = if self.kind == "Pin" {
            vec![
                self.name.clone(),
                self.layer.clone(),
                pos,
                self.record.lines().next().unwrap_or_default().into(),
            ]
        } else {
            vec![
                self.kind.into(),
                self.name.clone(),
                self.layer.clone(),
                if self.size.1 > 0 {
                    format!(
                        "{:.5} × {:.5}",
                        lib::length(self.size.0),
                        lib::length(self.size.1)
                    )
                } else if self.size.0 > 0 {
                    format!("W {:.5}", lib::length(self.size.0))
                } else {
                    String::new()
                },
                pos,
            ]
        };
        Row {
            key,
            cells,
            family: None,
        }
    }
    fn inspect(&self) -> String {
        use std::fmt::Write;
        let mut text = format!("{} {} · {}\n", self.kind, self.name, self.layer);
        if let Some(&p) = self.points.first() {
            let _ = writeln!(text, "X, Y (mm) · {}", xy(p));
        }
        if self.size.1 > 0 {
            let _ = writeln!(
                text,
                "Size {:.5} × {:.5} mm · Radius {:.5} mm",
                lib::length(self.size.0),
                lib::length(self.size.1),
                lib::length(self.radius)
            );
            if self.kind == "Pad" {
                let _ = writeln!(
                    text,
                    "{} {:.5} × {:.5} mm",
                    if self.drill.0 == self.drill.1 {
                        "Drill"
                    } else {
                        "Plated slot"
                    },
                    lib::length(self.drill.0),
                    lib::length(self.drill.1)
                );
            }
        } else if self.points.len() > 1 {
            let _ = writeln!(
                text,
                "Stroke {:.5} mm · Filled {}\nVertices (mm)",
                lib::length(self.size.0),
                self.filled
            );
            for &p in self.points {
                let _ = writeln!(text, "{}", xy(p));
            }
        }
        text.push_str(&self.record);
        text
    }
    fn path(&self, view: &View) -> Vec<Pos2> {
        let mut pts = self
            .points
            .iter()
            .map(|p| view.screen(*p))
            .collect::<Vec<_>>();
        if matches!(self.kind, "Assembly" | "Courtyard" | "Keepout") && !pts.is_empty() {
            pts.push(pts[0]);
        }
        pts
    }
    fn paint(
        &self,
        p: &egui::Painter,
        v: &View,
        selected: bool,
        mode: usize,
        levels: &query_panel::Levels,
        pointer: Option<Pos2>,
    ) -> bool {
        let Some(&point) = self.points.first() else {
            return false;
        };
        let color = match mode {
            1 => Color32::from_gray((255 - levels.mask) / 2),
            _ if selected => Color32::YELLOW,
            _ if self.layer.contains("Overlay") => Color32::WHITE,
            _ if self.layer == "Bottom" => Color32::LIGHT_BLUE,
            _ if self.layer == "Top" => Color32::LIGHT_RED,
            _ if self.kind == "Pad" => Color32::from_rgb(214, 146, 236),
            _ => Color32::LIGHT_GREEN,
        };
        let color = if mode == 2 {
            color.gamma_multiply(1. - f32::from(levels.dim) / 255.)
        } else {
            color
        };
        let center = v.screen(point);
        let scale = v.camera.scale / NATIVE_PER_MM;
        if let Some(o) = self.string {
            let mut hit = false;
            for mark in eda_engine::legend::marks(o) {
                let ends = [mark.from, mark.to]
                    .map(|q| v.screen(Point::new(q.x.round() as i64, q.y.round() as i64)));
                p.line_segment(ends, Stroke::new((o.width as f32 * scale).max(1.), color));
                hit |= pointer.is_some_and(|q| segment_distance(ends, q) < 4.);
            }
            return hit;
        }
        if self.kind == "Pin" {
            if mode == 1 {
                p.circle_filled(center, 9., Color32::from_black_alpha(levels.mask));
            } else if selected {
                p.circle_stroke(center, 8., (3., Color32::from_rgb(233, 86, 0)));
            }
            return pointer.is_some_and(|x| x.distance(center) < 9.);
        }
        if self.size.1 > 0 {
            let rect = Rect::from_center_size(
                center,
                vec2(self.size.0 as f32, self.size.1 as f32) * scale,
            );
            let radius = self.radius as f32 * scale;
            let draw = |rect: Rect, r: f32, c| {
                if r >= rect.width().min(rect.height()) / 2. {
                    let half = rect.size() * 0.5 - Vec2::splat(r);
                    p.line_segment([center - half, center + half], (2. * r, c));
                    p.circle_filled(center - half, r, c);
                    p.circle_filled(center + half, r, c);
                } else {
                    p.rect_filled(rect, r, c);
                }
            };
            if let Some((shape, bore)) = self.stack {
                let screen = |q: eda_engine::geometry::P| {
                    v.screen(Point::new(q.x.round() as i64, q.y.round() as i64))
                };
                pad_stack::paint(p, shape, screen, color, Stroke::NONE);
                if let Some(hole) = bore {
                    pad_stack::paint(p, hole, screen, Color32::BLACK, Stroke::NONE);
                }
            } else {
                draw(rect, radius, color);
                if self.drill.0 > 0 {
                    let size = vec2(self.drill.0 as f32, self.drill.1 as f32) * scale;
                    draw(
                        Rect::from_center_size(center, size),
                        size.min_elem() / 2.,
                        Color32::BLACK,
                    );
                }
            }
            if mode == 0 && rect.width() > 14. {
                let slotted = self.drill.0 != self.drill.1;
                p.text(
                    if slotted {
                        rect.center_bottom()
                    } else {
                        center
                    },
                    if slotted {
                        egui::Align2::CENTER_TOP
                    } else {
                        egui::Align2::CENTER_CENTER
                    },
                    &self.name,
                    egui::FontId::monospace(12.),
                    if self.drill.0 > 0 {
                        Color32::WHITE
                    } else {
                        Color32::BLACK
                    },
                );
            }
            return pointer.is_some_and(|x| {
                if let Some((shape, _)) = self.stack {
                    let d = (x - center) / scale;
                    let q = eda_engine::geometry::P {
                        x: point.x as f64 + d.x as f64,
                        y: point.y as f64 + (d.y * v.camera.vertical) as f64,
                    };
                    eda_engine::geometry::separation(
                        shape,
                        eda_engine::geometry::Shape::Circle(q, 0.),
                    ) <= 2. / scale as f64
                } else {
                    rect.expand(2.).contains(x)
                }
            });
        }
        let path = self.path(v);
        let width = (self.size.0 as f32 * scale).max(if selected { 3. } else { 1. });
        let hit = pointer.is_some_and(|x| {
            let mut inside = false;
            for pair in path.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let t = ((x - a).dot(b - a) / (b - a).length_sq().max(0.0001)).clamp(0., 1.);
                if x.distance(a.lerp(b, t)) <= width * 0.5 + 3. {
                    return true;
                }
                if self.filled
                    && (a.y > x.y) != (b.y > x.y)
                    && x.x < (b.x - a.x) * (x.y - a.y) / (b.y - a.y) + a.x
                {
                    inside = !inside;
                }
            }
            inside
        });
        if path.len() > 1 {
            let stroke = Stroke::new(width, color);
            if self.filled {
                let art = SymbolStroke {
                    id: Id::nil(),
                    ink: Default::default(),
                    width: self.size.0,
                    filled: true,
                    vertices: self.points.to_vec(),
                };
                crate::desktop::symbol_art::draw_stroke(p, &art, path, stroke);
            } else {
                p.line(path, stroke);
            }
        }
        hit
    }
}
impl Browser {
    pub(super) fn inspect(&mut self, items: &[Primitive<'_>], i: usize) {
        if self.filter.mode == 2 || self.filter.allowed(i) {
            self.inspection = Some(items[i].inspect());
        }
    }
    pub(super) fn primitive_panel(
        &mut self,
        ui: &mut egui::Ui,
        items: &[Primitive<'_>],
        pcb: bool,
        keyboard: bool,
    ) {
        let old = self.details.selected.clone();
        let mut all = false;
        let mut changed = false;
        if pcb {
            let kinds = items
                .iter()
                .map(|p| p.kind)
                .collect::<std::collections::BTreeSet<_>>();
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("All Types").clicked() {
                    self.filter.excluded.clear();
                    changed = true;
                }
                for k in kinds {
                    let mut on = !self.filter.excluded.contains(k);
                    if ui.checkbox(&mut on, k).changed() {
                        if on {
                            self.filter.excluded.remove(k);
                        } else {
                            self.filter.excluded.insert(k.into());
                        }
                        changed = true;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (off, label) in [
                    (&mut self.filter.select_off, "Select"),
                    (&mut self.filter.zoom_off, "Zoom"),
                    (&mut self.filter.keep, "Clear Existing"),
                ] {
                    let mut on = !*off;
                    if ui.checkbox(&mut on, label).changed() {
                        *off = !on;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (i, mode) in ["Normal", "Mask", "Dim"].iter().enumerate() {
                    ui.selectable_value(&mut self.filter.mode, i, *mode);
                }
                if ui.small_button("Clear").clicked() {
                    if self.filter.query {
                        self.clear_query()
                    } else {
                        self.filter.cleared = true
                    }
                }
                if ui.small_button("Apply").clicked() {
                    self.filter.cleared = false;
                }
            });
        }
        let old_mask = self.details.mask.clone();
        self.details
            .search(ui, if pcb { "Primitives" } else { "Pins" });
        changed |= self.details.mask != old_mask;
        let mut rows: Vec<_> = items
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                !self.filter.excluded.contains(p.kind)
                    && (!self.filter.query || self.filter.mode != 1 || self.filter.allowed(*i))
            })
            .map(|(i, p)| p.row(i))
            .collect();
        let keys = self.details.prepare(&mut rows);
        ui.horizontal_wrapped(|ui| {
            all = ui.small_button("Select All").clicked();
            if !self.details.prefix.is_empty() {
                ui.label(format!("Jump · {}", self.details.prefix));
            }
        });
        if self.detail_focus && keyboard {
            self.details.keyboard(ui, &rows, &keys);
        }
        let mut inspect = None;
        let mut click = false;
        self.details.table(
            ui,
            &rows,
            if pcb {
                &["Type", "No.", "Layer", "Size mm", "X, Y mm"]
            } else {
                &["Number", "Name", "X, Y mm", "Electrical / mapping"]
            },
            ui.available_height().max(130.),
            |r, row| {
                if r.clicked() || r.secondary_clicked() {
                    self.detail_focus = true;
                    click = true;
                }
                if r.double_clicked() {
                    inspect = Some(row.key);
                }
                r.context_menu(|ui| {
                    if ui.button("Clear Filter").clicked() {
                        self.filter.query = false;
                        self.filter.applied = None;
                        self.locate.clear_applied();
                        ui.close()
                    }
                    if ui.button("Find Similar Objects…").clicked() {
                        self.locate.reference = Some(row.key);
                        ui.close()
                    }
                    if ui.button("Properties").clicked() {
                        inspect = Some(row.key);
                        ui.close();
                    }
                    if ui.button("Select All").clicked() {
                        all = true;
                        ui.close();
                    }
                });
            },
        );
        if all {
            self.detail_focus = true;
            self.details.all(&keys);
        }
        if click || all || old != self.details.selected || changed {
            if self.filter.keep && click && !ui.input(|i| i.modifiers.ctrl || i.modifiers.command) {
                for k in old {
                    if keys.contains(&k) && !self.details.selected.contains(&k) {
                        self.details.selected.push(k);
                    }
                }
            }
            self.filter
                .apply_selection(&self.details.selected, &keys, items.len());
            self.zoom_to = !self.filter.zoom_off && self.details.active.is_some();
        }
        if let Some(i) = inspect {
            self.inspect(items, i);
        }
    }
    fn fit(&self, rect: Rect, sym: Option<&Symbol>, items: &[Primitive<'_>]) -> Camera {
        let mut min = Point::new(i64::MAX, i64::MAX);
        let mut max = Point::new(i64::MIN, i64::MIN);
        let mut include = |p: Point, dx: i64, dy: i64| {
            min.x = min.x.min(p.x - dx);
            max.x = max.x.max(p.x + dx);
            min.y = min.y.min(p.y - dy);
            max.y = max.y.max(p.y + dy);
        };
        if !self.zoom_to
            && let Some(s) = sym
        {
            for p in symbol_body_corners(s)
                .into_iter()
                .chain(symbol_fields::library_bounds(s))
            {
                include(p, 0, 0);
            }
            for a in &s.annotations {
                include(a.position, a.height, a.height);
            }
        }
        for (i, item) in items.iter().enumerate() {
            if self.zoom_to
                && !(if self.filter.query {
                    self.filter.applied.as_ref().is_some_and(|s| s.contains(&i))
                } else {
                    self.details.selected.contains(&i)
                })
            {
                continue;
            }
            if let Some(o) = item.string {
                for q in eda_engine::legend::marks(o)
                    .into_iter()
                    .flat_map(|m| [m.from, m.to])
                {
                    include(
                        Point::new(q.x.round() as i64, q.y.round() as i64),
                        o.width / 2,
                        o.width / 2,
                    )
                }
            }
            for p in item.points {
                include(*p, item.size.0 / 2, item.size.1 / 2);
            }
        }
        if min.x > max.x {
            min = Point::default();
            max = min;
        }
        let mut camera = Camera::fit(rect, (min, max));
        // Footprint Y increases upwards, as on the PCB canvas. Keep the
        // transform on the camera so paint, hits, pan and zoom agree.
        if sym.is_none() {
            camera.vertical = -1.;
        }
        camera.scale *= if self.zoom_to { 0.45 } else { 0.82 };
        camera
    }
    fn paint(
        &self,
        p: &egui::Painter,
        view: &View,
        sym: Option<&Symbol>,
        items: &[Primitive<'_>],
        pointer: Option<Pos2>,
    ) -> Option<usize> {
        p.rect_filled(
            view.rect,
            0.,
            if let Some(_s) = sym {
                palette::rgb(Palette::get(p).paper)
            } else {
                Color32::from_gray(25)
            },
        );
        if let Some(s) = sym {
            symbol_fields::draw_preview(p, view, s);
        }
        let mut hit = None;
        for selected in [false, true] {
            for (i, item) in items.iter().enumerate() {
                let allowed = self.filter.allowed(i);
                let highlight = allowed
                    && !self.filter.select_off
                    && !self.filter.cleared
                    && self.details.selected.contains(&i);
                if selected != highlight {
                    continue;
                }
                if item.paint(
                    p,
                    view,
                    selected,
                    if allowed { 0 } else { self.filter.mode },
                    &self.levels,
                    pointer,
                ) && (allowed || self.filter.mode == 2)
                {
                    hit = Some(i);
                }
            }
        }
        hit
    }
    pub(super) fn canvas(
        &mut self,
        ui: &mut egui::Ui,
        sym: Option<&Symbol>,
        items: &[Primitive<'_>],
        keyboard: bool,
    ) -> (Option<Key>, Option<Action>) {
        let (rect, r) = ui.allocate_exact_size(
            ui.available_size().max(vec2(1., 1.)),
            Sense::click_and_drag(),
        );
        let pointer = r.hover_pos();
        if keyboard && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::PageDown)) {
            self.camera = None;
        }
        let mut camera = self
            .camera
            .filter(|_| !self.zoom_to)
            .unwrap_or_else(|| self.fit(rect, sym, items));
        self.zoom_to = false;
        if r.dragged() {
            camera.pan(r.drag_delta());
        }
        let mut zoom = 1.;
        if keyboard {
            if ui.input(|i| i.key_pressed(Key::PageUp)) {
                zoom = 1.5;
            }
            if ui.input(|i| i.key_pressed(Key::PageDown)) {
                zoom = 1. / 1.5;
            }
        }
        if pointer.is_some() {
            zoom *= ui.input(|i| (i.smooth_scroll_delta.y * 0.01).exp());
        }
        if let Some(f) = &mut self.magnify {
            *f = (*f * zoom).clamp(1.25, 20.);
        } else if zoom != 1. {
            camera.zoom_at(rect, pointer.unwrap_or(rect.center()), zoom);
        }
        let mut view = View {
            pcb_origin: None,
            rect,
            camera,
        };
        let pointer = self.locate.position(ui, &r, &mut view);
        self.camera = Some(view.camera);
        let p = ui.painter_at(rect);
        let hit = self.paint(&p, &view, sym, items, pointer);
        if let Some(at) = self.locate.marker {
            p.circle_stroke(view.screen(at), 10., (2., Color32::from_rgb(241, 128, 10)));
        }
        if self.locate.picking {
            r.clone().on_hover_cursor(egui::CursorIcon::Crosshair);
            if r.secondary_clicked() {
                self.locate.picking = false
            }
            if r.clicked()
                && let Some(i) = hit
            {
                self.locate.reference = Some(i);
                self.locate.picking = false
            }
            return (None, None);
        }
        if let Some(f) = self.magnify {
            if let Some(at) = pointer {
                let lens = Rect::from_center_size(at, vec2(190., 154.));
                let mut camera = camera;
                camera.center = view.world_mm(at);
                camera.scale *= f;
                self.paint(
                    &p.with_clip_rect(lens),
                    &View {
                        pcb_origin: None,
                        rect: lens,
                        camera,
                    },
                    sym,
                    items,
                    None,
                );
                p.rect_stroke(lens, 0., (2., Color32::WHITE), egui::StrokeKind::Inside);
            }
            if r.clicked() || r.secondary_clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                self.magnify = None;
            }
            return (None, None);
        }
        if r.clicked() {
            self.detail_focus = true;
            if let Some(i) = hit {
                if self.filter.cleared {
                    // Temporary inspection must preserve the saved filter for Apply.
                    self.inspect(items, i);
                    return (None, None);
                }
                if !self.details.mask.is_empty() || self.filter.excluded.contains(items[i].kind) {
                    self.details.mask.clear();
                    self.filter.excluded.remove(items[i].kind);
                }
                self.details
                    .click(i, &[i], ui.input(|i| i.modifiers), false);
                self.details.reveal = true;
                let visible: Vec<_> = items
                    .iter()
                    .enumerate()
                    .filter_map(|(j, p)| (!self.filter.excluded.contains(p.kind)).then_some(j))
                    .collect();
                self.filter
                    .apply_selection(&self.details.selected, &visible, items.len());
                if r.double_clicked() {
                    self.inspect(items, i);
                }
            }
        }
        let mut next = None;
        let mut a = None;
        if r.secondary_clicked() {
            self.context_hit = hit;
        }
        let context_hit = self
            .context_hit
            .filter(|&i| self.filter.mode == 2 || self.filter.allowed(i));
        r.context_menu(|ui| {
            if ui.button("Clear Filter").clicked() {
                self.filter.query = false;
                self.filter.applied = None;
                self.locate.clear_applied();
                ui.close()
            }
            if let Some(i) = context_hit
                && ui.button("Find Similar Objects…").clicked()
            {
                self.locate.reference = Some(i);
                ui.close()
            }
            if ui.button("Jump…    J").clicked() {
                self.locate.begin_jump();
                ui.close()
            }
            ui.menu_button("Tools", |ui| {
                if sym.is_none() {
                    footprint_tools(ui, &mut self.tools, self.loose, self.readonly);
                }
                for (label, key) in [
                    ("First", Key::Home),
                    ("Next", Key::ArrowDown),
                    ("Previous", Key::ArrowUp),
                    ("Last", Key::End),
                ] {
                    if ui.button(label).clicked() {
                        next = Some(key);
                        ui.close();
                    }
                }
            });
            if ui.button("Fit").clicked() {
                self.camera = None;
                ui.close();
            }
            if sym.is_none() && ui.button("Magnify").clicked() {
                self.magnify = Some(2.);
                ui.close();
            }
            if let Some(i) = context_hit
                && ui.button("Primitive Properties").clicked()
            {
                self.inspect(items, i);
                ui.close();
            }
            if let Some(cmd) = actions(self.readonly, ui, sym.is_none(), true) {
                a = Some(cmd);
                ui.close();
            }
        });
        (next, a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pcb_library_uses_board_projection_for_hits_and_navigation() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/libraries/copperfold-kicad-sample/CF-AXIAL.kicad_mod");
        let (s, _) = eda_engine::kicad_project::convert_selection(None, false, &[source]).unwrap();
        let fp = &s.footprints.footprints[0];
        let items = items(&s, fp.id, true);
        let browser = Browser::default();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(640., 480.));
        let mut view = View {
            pcb_origin: None,
            rect,
            camera: browser.fit(rect, None, &items),
        };
        let pad = |name: &str| {
            items
                .iter()
                .position(|p| p.kind == "Pad" && p.name == name)
                .unwrap()
        };
        let (a, k) = (pad("A"), pad("K"));
        let center = |v: &View, i: usize| v.screen(items[i].points[0]);
        let (left, right) = (center(&view, a), center(&view, k));
        assert!(left.x < right.x && left.y < right.y);
        let rotated = view.screen(eda_engine::geometry::rotate(items[k].points[0], 90, false));
        assert!(rotated.x > view.screen(Point::default()).x && rotated.y < left.y);
        let delta = vec2(21., -17.);
        view.camera.pan(delta);
        view.camera.zoom_at(rect, left + delta, 1.25);
        assert!(center(&view, a).distance(left + delta) < 0.01);
        let native = view.world_mm(left + delta);
        assert!((native - vec2(-2., 1.)).length() < 0.001);
        assert!(items[a].inspect().contains("-2.00000, 1.00000"));
        egui::Context::default()
            .run_ui(Default::default(), |ui| {
                for i in [a, k] {
                    assert_eq!(
                        browser.paint(ui.painter(), &view, None, &items, Some(center(&view, i))),
                        Some(i)
                    );
                }
            })
            .textures_delta
            .clear();
        let sch = eda_engine::fixture::empty_project("Sheet");
        assert_eq!(
            browser
                .fit(rect, Some(&sch.symbols.symbols[0]), &[])
                .vertical,
            1.
        );
    }

    #[test]
    fn project_browser_retains_slot_dimensions_and_omissions() {
        use eda_engine::library::packages::{self, Family};
        let mut spec = Family::Pga.preset();
        spec.slot_um = 1200;
        spec.omit = vec!["A1".into()];
        let f = packages::generate(&spec).unwrap().footprint;
        let id = f.id;
        let mut s = eda_engine::fixture::empty_project("Slots");
        s.footprints.footprints.push(f);
        let items = items(&s, id, true);
        let slots: Vec<_> = items.iter().filter(|item| item.kind == "Pad").collect();
        assert_eq!(slots.len(), 35);
        assert_eq!(slots[0].name, "A2");
        assert!(
            slots
                .iter()
                .all(|item| item.drill == (lib::mm(0.8), lib::mm(1.2))
                    && item.inspect().contains("Plated slot"))
        );
    }
}
