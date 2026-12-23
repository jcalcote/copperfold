use super::*;
use egui::Pos2;
use pubdoc::Graphic;
#[derive(Default)]
pub(super) struct Sketch {
    handle: Option<Handle>,
    pub through: bool,
    pub remove: bool,
    points: Vec<[f64; 2]>,
    pub image: Graphic,
}
impl Sketch {
    pub fn resizing(&self) -> bool {
        self.handle.is_some()
    }
    pub fn back(&mut self) {
        self.points.pop();
    }
    pub fn prompt(&self, k: Kind) -> String {
        let what = match (k, self.points.len()) {
            (Kind::Region, _) => "Pick vertices · Backspace retracts · Right-click closes",
            (Kind::Arc, 0) if self.through => "Pick start",
            (Kind::Arc, 1) if self.through => "Pick point on arc",
            (Kind::Arc, _) if self.through => "Pick end",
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
        let candidate = if self.sketch.through {
            draft
                .as_slice()
                .try_into()
                .ok()
                .and_then(Object::arc_through)
        } else {
            Object::graphic_from(k, &draft)
        };
        let Some(mut o) = candidate else {
            if draft.len() > 1 {
                painter.add(egui::Shape::line(
                    draft.iter().copied().map(screen).collect(),
                    stroke,
                ));
            }
            if let Some(&a) = points.last() {
                painter.line_segment([screen(a), screen(at)], stroke);
            }
            if done
                || clicked && k != Kind::Region && draft.len() >= if k == Kind::Arc { 3 } else { 2 }
            {
                self.error = "Invalid geometry · Retry, Backspace or Esc".into();
            } else if clicked && draft.len() <= 4096 {
                *points = draft;
            }
            return;
        };
        let mut vertices = if k == Kind::Picture {
            o.graphic = self.sketch.image.clone();
            fit_picture(&mut o, 0);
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
            let items = &mut d.sheets[self.index].items;
            if items.len() >= 2048 {
                self.error = "Sheet is full".into();
                return;
            }

            self.error.clear();
            self.selected = Some(items.len());
            items.push(o);
            points.clear();
        } else if clicked {
            *points = draft;
        }
    }
}
fn fit_picture(o: &mut Object, axis: usize) {
    if !o.graphic.stretch
        && let Some(ratio) = o.graphic.aspect()
    {
        let width = if axis == 0 {
            o.size[0]
        } else {
            o.size[1] * ratio
        };
        let w = width.clamp(1_f64.max(ratio), 3000_f64.min(3000. * ratio));
        o.size = [w, (w / ratio).clamp(1., 3000.)];
    }
}
pub(super) fn controls(ui: &mut Ui, o: &mut Object, error: &mut String) {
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
        let old = o.size;
        properties::pair(ui, "Size", &mut o.size, 1.);
        if o.kind == Kind::Picture {
            let mut maintain = !o.graphic.stretch;
            let changed = ui
                .checkbox(&mut maintain, "Maintain Aspect Ratio")
                .changed();
            o.graphic.stretch = !maintain;
            if changed || old != o.size {
                fit_picture(o, usize::from(old[0] == o.size[0] && !changed));
            }
            if ui.button("Replace Graphic…").clicked() {
                match picture() {
                    Ok(Some(g)) => {
                        o.graphic.png = g.png;
                        fit_picture(o, 0);
                        error.clear();
                    }
                    Ok(None) => (),
                    Err(e) => *error = e.to_string(),
                }
            }
        }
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
            if pts != o.graphic_points() {
                let Some(new) = Object::graphic_from(o.kind, &pts) else {
                    *error = "Invalid vertices".into();
                    return;
                };
                o.at = new.at;
                o.size = new.size;
                o.graphic.points = new.graphic.points;
            }
        });
    }
}
#[derive(Clone, Copy)]
enum Handle {
    Vertex(usize),
    Side(usize),
    Insert(usize),
    Remove(usize),
}

fn reshape(o: &Object, handle: Handle, pt: [f64; 2]) -> Option<Object> {
    let mut pts = o.graphic_points();
    let n = pts.len();
    match handle {
        Handle::Vertex(i) => pts[i] = pt,
        Handle::Remove(i) => {
            pts.remove(i);
        }
        Handle::Insert(i) => pts.insert(i + 1, pt),
        Handle::Side(i) => {
            let j = (i + 1) % n;
            let normal = [pts[j][1] - pts[i][1], pts[i][0] - pts[j][0]];
            let dot = (pt[0] - pts[i][0]) * normal[0] + (pt[1] - pts[i][1]) * normal[1];
            let t = dot / (normal[0] * normal[0] + normal[1] * normal[1]);
            for k in [i, j] {
                for (v, d) in pts[k].iter_mut().zip(normal) {
                    *v += d * t;
                }
            }
        }
    }
    Object::graphic_from(o.kind, &pts)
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
                    vec![p[0], center]
                } else {
                    vec![p[0], p[96], p[48], center]
                }
            }
            Kind::Picture | Kind::Rectangle => vec![o.at, [x + w, y], [x + w, y + h], [x, y + h]],
            _ => o.graphic_points(),
        };
        let painter = ui.painter_at(r.rect);
        let mut handles: Vec<_> = points
            .iter()
            .enumerate()
            .map(|(i, &p)| (Handle::Vertex(i), screen(p)))
            .collect();
        let sides = match o.kind {
            Kind::Line => 1,
            Kind::Region => points.len(),
            _ => 0,
        };
        let start = r.drag_started_by(egui::PointerButton::Primary);
        let ctrl = ui.input(|i| i.modifiers.ctrl);
        let origin = ui.input(|i| i.pointer.press_origin());
        for i in 0..sides {
            let a = screen(points[i]);
            let b = screen(points[(i + 1) % points.len()]);
            handles.push((Handle::Side(i), a.lerp(b, 0.5)));
            if start
                && ctrl
                && o.kind == Kind::Region
                && let Some(pos) = origin
                && annotation::closest(pos, [a, b]).distance(pos) <= 5.
            {
                self.handle = Some(Handle::Insert(i));
            }
        }
        for (_, p) in &handles {
            painter.rect_filled(
                Rect::from_center_size(*p, egui::Vec2::splat(7.)),
                0.,
                Color32::BLUE,
            );
        }
        if start
            && let Some(pos) = origin
            && let Some(&(handle, _)) = handles
                .iter()
                .filter(|(_, p)| pos.distance(*p) <= 6.)
                .min_by(|a, b| pos.distance(a.1).total_cmp(&pos.distance(b.1)))
        {
            self.handle = Some(match handle {
                Handle::Vertex(i) if ctrl && o.kind == Kind::Region => Handle::Remove(i),
                _ => handle,
            });
        }
        let Some(mut handle) = self.handle else {
            return false;
        };
        let done = r.drag_stopped_by(egui::PointerButton::Primary);
        if self.remove
            && o.kind == Kind::Region
            && let Handle::Vertex(i) = handle
        {
            handle = Handle::Remove(i);
        }
        if done
            || ui.input(|i| !i.focused || !i.pointer.primary_down() || i.pointer.secondary_down())
        {
            self.handle = None;
            self.remove = false;
            if !done {
                return true;
            }
        }
        let Some(pos) = ui
            .input(|i| i.pointer.latest_pos())
            .filter(|p| r.rect.contains(*p) && ui.clip_rect().contains(*p))
        else {
            return true;
        };
        let n = if let Handle::Vertex(i) = handle { i } else { 0 };
        let v = (pos - r.rect.min) / z;
        let pt = grid.position([v.x as f64, v.y as f64]);
        let mut next = o.clone();
        if matches!(o.kind, Kind::Arc | Kind::Circle) && n == points.len() - 1 {
            next.at = pt.map(|v| v - w / 2.);
        } else if matches!(o.kind, Kind::Arc | Kind::Circle) {
            let dx = pt[0] - center[0];
            let dy = center[1] - pt[1];
            if dx.hypot(dy) < 1e-9 {
                return true;
            }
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
            let frame = matches!(o.kind, Kind::Picture | Kind::Rectangle);
            let fixed = points[(n + 2) % points.len()];
            let candidate = if frame {
                Object::graphic_from(o.kind, &[pt, fixed])
            } else {
                reshape(o, handle, pt)
            };
            let Some(shape) = candidate else {
                painter.text(
                    pos,
                    egui::Align2::LEFT_BOTTOM,
                    "Invalid geometry",
                    egui::FontId::proportional(14.),
                    Color32::RED,
                );
                return true;
            };
            next.size = shape.size;
            next.at = shape.at;
            next.graphic.points = shape.graphic.points;
            if o.kind == Kind::Picture {
                fit_picture(&mut next, 0);
                next.at = std::array::from_fn(|a| {
                    if pt[a] < fixed[a] {
                        fixed[a] - next.size[a]
                    } else {
                        fixed[a]
                    }
                });
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn side_drag_is_normal_and_insert_delete_validate_the_closing_edge() {
        let o = Object::graphic_from(Kind::Region, &[[5., 5.], [45., 5.], [45., 45.], [5., 45.]])
            .unwrap();
        let next = reshape(&o, Handle::Side(0), [38., 15.]).unwrap();
        assert_eq!(next.graphic_points()[..2], [[5., 15.], [45., 15.]]);
        let extra = reshape(&o, Handle::Insert(3), [0., 15.]).unwrap();
        assert_eq!(extra.graphic_points().len(), 5);
        assert_eq!(
            reshape(&extra, Handle::Remove(4), [0.; 2])
                .unwrap()
                .graphic_points(),
            o.graphic_points()
        );
        assert!(reshape(&o, Handle::Insert(3), [60., 15.]).is_none());
        let tri = reshape(&o, Handle::Remove(3), [0.; 2]).unwrap();
        assert!(reshape(&tri, Handle::Remove(0), [0.; 2]).is_none());
    }
}
