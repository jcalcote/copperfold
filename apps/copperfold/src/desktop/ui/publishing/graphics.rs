use super::*;
use egui::Pos2;
use pubdoc::Graphic;
#[derive(Default)]
pub(super) struct Sketch {
    handle: Option<usize>,
    points: Vec<[f64; 2]>,
    pub image: Graphic,
}
impl Sketch {
    pub fn prompt(&self, k: Kind) -> String {
        let what = match (k, self.points.len()) {
            (Kind::Region, _) => "Pick vertices · Right-click to finish",
            (Kind::Circle | Kind::Arc, 0) => "Pick center",
            (Kind::Circle | Kind::Arc, 1) => "Pick radius",
            (Kind::Arc, _) => "Pick end angle counterclockwise",
            (_, 0) => "Pick first point",
            _ => "Pick end point",
        };
        format!("{k:?} · {what} · Esc cancels")
    }
}
pub(super) fn picture() -> Result<Option<Graphic>> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Image", &["jpg", "jpeg", "bmp", "png"])
        .pick_file()
    else {
        return Ok(None);
    };
    let mut reader = image::ImageReader::open(path)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    reader.limits(limits);
    let mut buf = std::io::Cursor::new(Vec::new());
    reader
        .decode()?
        .write_to(&mut buf, image::ImageFormat::Png)?;
    let mut g = Graphic::default();
    g.embed(buf.get_ref())?;
    Ok(Some(g))
}
pub(super) fn hit(o: &Object, pos: Pos2, screen: impl Fn([f64; 2]) -> Pos2) -> bool {
    let mut pts: Vec<_> = o.graphic_points().into_iter().map(&screen).collect();
    if o.kind == Kind::Picture {
        return Rect::from_two_pos(
            screen(o.at),
            screen([o.at[0] + o.size[0], o.at[1] + o.size[1]]),
        )
        .contains(pos);
    }
    if o.kind == Kind::Region {
        pts.push(pts[0]);
    }
    let mut inside = false;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if annotation::closest(pos, [a, b]).distance(pos) < 5. {
            return true;
        }
        if (a.y > pos.y) != (b.y > pos.y) && pos.x < (b.x - a.x) * (pos.y - a.y) / (b.y - a.y) + a.x
        {
            inside = !inside;
        }
    }
    inside && o.graphic.filled && !matches!(o.kind, Kind::Line | Kind::Arc)
}
impl Editor {
    pub(super) fn sketch_input(&mut self, ui: &Ui, r: &egui::Response, z: f32, k: Kind) {
        let done = r.secondary_clicked();
        if done && (k != Kind::Region || self.sketch.points.len() < 3) {
            self.clear_selection();
            return;
        }
        let Some(pos) = r.hover_pos() else { return };
        let d = &mut self.book.documents[self.doc];
        let p = (pos - r.rect.min) / z;
        let at = motion::effective(ui, d.grid).position([p.x as f64, p.y as f64]);
        let screen = |[x, y]: [f64; 2]| r.rect.min + egui::vec2(x as f32, y as f32) * z;
        let painter = ui.painter_at(r.rect);
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        let stroke = egui::Stroke::new(1.5, Color32::DARK_BLUE);
        painter.circle_stroke(screen(at), 4., stroke);
        let points = &mut self.sketch.points;
        let clicked =
            r.clicked() || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let mut draft = points.clone();
        if !done && draft.last() != Some(&at) {
            draft.push(at);
        }
        let Some(mut o) = Object::graphic_from(k, &draft) else {
            if let Some(&a) = points.last() {
                painter.line_segment([screen(a), screen(at)], stroke);
            }
            if clicked {
                *points = draft;
            }
            return;
        };
        let mut vertices = if k == Kind::Picture {
            let mut frame = o.clone();
            frame.kind = Kind::Rectangle;
            frame.graphic_points()
        } else {
            o.graphic_points()
        };
        if k == Kind::Region {
            vertices.push(vertices[0]);
        }
        painter.add(egui::Shape::line(
            vertices.into_iter().map(screen).collect(),
            stroke,
        ));
        if done || clicked && k != Kind::Region {
            if k == Kind::Picture {
                o.graphic = self.sketch.image.clone();
            }
            let items = &mut d.sheets[self.index].items;
            self.selected = Some(items.len());
            items.push(o);
            points.clear();
        } else if clicked {
            *points = draft;
        }
    }
}
pub(super) fn controls(ui: &mut Ui, o: &mut Object) {
    if matches!(o.kind, Kind::Circle | Kind::Arc) {
        ui.label("Radius");
        let mut radius = o.size[0] / 2.;
        if ui
            .add(DragValue::new(&mut radius).speed(0.1).range(0.5..=1500.))
            .changed()
        {
            o.at = o.at.map(|v| v + o.size[0] / 2. - radius);
            o.size = [radius * 2.; 2];
        }
    } else {
        properties::pair(ui, "Size", &mut o.size, 1.);
    }
    if o.kind == Kind::Arc {
        ui.label("Start angle / sweep");
        ui.horizontal(|ui| {
            ui.add(
                DragValue::new(&mut o.graphic.start)
                    .range(-360.0..=360.)
                    .suffix("°"),
            );
            ui.add(
                DragValue::new(&mut o.graphic.sweep)
                    .range(0.01..=360.)
                    .suffix("°"),
            );
        });
    }
    if o.kind != Kind::Picture {
        ui.horizontal(|ui| {
            ui.color_edit_button_srgb(&mut o.graphic.ink);
            ui.add(
                DragValue::new(&mut o.graphic.width)
                    .speed(0.01)
                    .range(0.01..=10.)
                    .suffix(" mm"),
            );
        });
        if !matches!(o.kind, Kind::Arc | Kind::Line) {
            ui.horizontal(|ui| {
                ui.checkbox(&mut o.graphic.filled, "Fill");
                ui.color_edit_button_srgb(&mut o.graphic.fill);
            });
        }
    }
    ui.horizontal(|ui| {
        if ui.button("Rotate 90°").clicked() {
            o.transform_graphic(false);
        }
        if ui.button("Mirror X").clicked() {
            o.transform_graphic(true);
        }
    });
    if matches!(o.kind, Kind::Line | Kind::Region) {
        ui.collapsing("Vertices", |ui| {
            let mut pts = o.graphic_points();
            for (i, p) in pts.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    properties::pair(ui, &format!("{}", i + 1), p, -3000.)
                });
            }
            if pts != o.graphic_points()
                && let Some(new) = Object::graphic_from(o.kind, &pts)
            {
                o.at = new.at;
                o.size = new.size;
                o.graphic.points = new.graphic.points;
            }
        });
    }
}
impl Sketch {
    pub fn resize(
        &mut self,
        ui: &Ui,
        r: &egui::Response,
        o: &mut Object,
        z: f32,
        grid: pubdoc::DrawingGrid,
    ) -> bool {
        let screen = |[x, y]: [f64; 2]| r.rect.min + egui::vec2(x as f32, y as f32) * z;
        let [x, y] = o.at;
        let [w, h] = o.size;
        let center = [x + w / 2., y + h / 2.];
        let points = match o.kind {
            Kind::Circle | Kind::Arc => {
                let p = o.graphic_points();
                if o.kind == Kind::Circle {
                    vec![p[0]]
                } else {
                    vec![p[0], p[96], p[48]]
                }
            }
            Kind::Picture | Kind::Rectangle => vec![o.at, [x + w, y], [x + w, y + h], [x, y + h]],
            _ => o.graphic_points(),
        };
        let painter = ui.painter_at(r.rect);
        for (i, p) in points.iter().enumerate() {
            painter.rect_filled(
                Rect::from_center_size(screen(*p), egui::Vec2::splat(7.)),
                0.,
                Color32::BLUE,
            );
            if r.drag_started_by(egui::PointerButton::Primary)
                && ui
                    .input(|s| s.pointer.press_origin())
                    .is_some_and(|pos| pos.distance(screen(*p)) <= 6.)
            {
                self.handle = Some(i);
            }
        }
        let Some(n) = self.handle else { return false };
        if r.drag_stopped() {
            self.handle = None;
        }
        let Some(pos) = ui.input(|i| i.pointer.latest_pos()) else {
            return true;
        };
        let v = (pos - r.rect.min) / z;
        let pt = grid.position([v.x as f64, v.y as f64]);
        let mut next = o.clone();
        if matches!(o.kind, Kind::Arc | Kind::Circle) {
            let dx = pt[0] - center[0];
            let dy = center[1] - pt[1];
            let a = dy.atan2(dx).to_degrees();
            if o.kind == Kind::Arc && n < 2 {
                let g = &mut next.graphic;
                if n == 0 {
                    g.sweep = (g.start + g.sweep - a).rem_euclid(360.);
                    g.start = a;
                } else {
                    g.sweep = (a - g.start).rem_euclid(360.);
                }
                if g.sweep < 0.01 {
                    return true;
                }
            } else {
                let rad = dx.hypot(dy).clamp(0.5, 1500.);
                next.size = [2. * rad; 2];
                next.at = center.map(|v| v - rad);
            }
        } else {
            let mut pts = points;
            if matches!(o.kind, Kind::Picture | Kind::Rectangle) {
                pts = vec![pt, pts[(n + 2) % 4]];
            } else if let Some(p) = pts.get_mut(n) {
                *p = pt;
            }
            let Some(shape) = Object::graphic_from(o.kind, &pts) else {
                return true;
            };
            next.size = shape.size;
            next.at = shape.at;
            next.graphic.points = shape.graphic.points;
        }
        let mut outline = next.clone();
        if o.kind == Kind::Picture {
            outline.kind = Kind::Rectangle;
        }
        let mut p = outline.graphic_points();
        if o.kind == Kind::Region {
            p.push(p[0]);
        }
        painter.add(egui::Shape::line(
            p.into_iter().map(screen).collect(),
            egui::Stroke::new(1.5, Color32::BLUE),
        ));
        if r.drag_stopped() {
            *o = next;
        }
        true
    }
}
