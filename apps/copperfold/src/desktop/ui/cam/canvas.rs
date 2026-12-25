use super::*;
use eframe::egui::{PointerButton, Pos2, Rect, Vec2};
use resvg::tiny_skia as sk;
pub(super) type Frame = (View, Vec<Style>, egui::ColorImage);
pub(super) fn mm(p: Point) -> Vec2 {
    Vec2::new(p.0 as f32, p.1 as f32) / MM as f32
}
fn screen(view: View, p: Point) -> Pos2 {
    view.rect.center() + (mm(p) - view.camera.center) * view.camera.scale * Vec2::new(1., -1.)
}
fn render(view: View, data: &Snapshot, styles: &[Style]) -> egui::ColorImage {
    let factor = (4096. / view.rect.size().max_elem()).min(1.);
    let (w, h) = (
        (view.rect.width() * factor).ceil() as u32,
        (view.rect.height() * factor).ceil() as u32,
    );
    let mut out = sk::Pixmap::new(w, h).unwrap();
    out.fill(sk::Color::from_rgba8(17, 23, 32, 255));
    let mut film = sk::Pixmap::new(w, h).unwrap();
    let k = factor * view.camera.scale / MM as f32;
    let xy = |p| (screen(view, p) - view.rect.min) * factor;
    for (l, s) in data.layers.iter().zip(styles) {
        if !s.on || l.features.is_empty() {
            continue;
        }
        film.data_mut().fill(0);
        let mut paint = sk::Paint::default();
        paint.set_color_rgba8(s.color.r(), s.color.g(), s.color.b(), 255);
        for f in &l.features {
            paint.blend_mode = if f.clear {
                sk::BlendMode::Clear
            } else {
                sk::BlendMode::SourceOver
            };
            let mut path = sk::PathBuilder::new();
            let mut transform = sk::Transform::default();
            match &f.kind {
                Kind::Stroke(a, b) | Kind::Slot(a, b) if a != b => {
                    let a = xy(*a);
                    let b = xy(*b);
                    path.move_to(a.x, a.y);
                    path.line_to(b.x, b.y);
                    let stroke = sk::Stroke {
                        width: l.tools[&f.tool].width as f32 * k,
                        line_cap: sk::LineCap::Round,
                        ..Default::default()
                    };
                    if let Some(p) = path.finish() {
                        film.stroke_path(&p, &paint, &stroke, Default::default(), None)
                    }
                    continue;
                }
                Kind::Region(pts) => {
                    let p = xy(pts[0]);
                    path.move_to(p.x, p.y);
                    for &p in &pts[1..] {
                        let p = xy(p);
                        path.line_to(p.x, p.y)
                    }
                    path.close();
                }
                _ => {
                    let t = &l.tools[&f.tool];
                    let p = xy(f.kind.center());
                    transform = sk::Transform::from_rotate_at(-t.angle as f32, p.x, p.y);
                    let x = t.width as f32 * k / 2.;
                    let y = t.height as f32 * k / 2.;
                    let r = t.radius as f32 * k;
                    let (a, b, c, d) = (p.x - x, p.y - y, p.x + x, p.y + y);
                    let q = r * 0.447715;
                    path.move_to(a + r, b);
                    path.line_to(c - r, b);
                    path.cubic_to(c - q, b, c, b + q, c, b + r);
                    path.line_to(c, d - r);
                    path.cubic_to(c, d - q, c - q, d, c - r, d);
                    path.line_to(a + r, d);
                    path.cubic_to(a + q, d, a, d - q, a, d - r);
                    path.line_to(a, b + r);
                    path.cubic_to(a, b + q, a + q, b, a + r, b);
                    path.close();
                }
            }
            if let Some(p) = path.finish() {
                film.fill_path(&p, &paint, sk::FillRule::EvenOdd, transform, None)
            }
        }
        let paint = sk::PixmapPaint {
            opacity: if l.drill { 0.95 } else { 0.68 },
            ..Default::default()
        };
        out.draw_pixmap(0, 0, film.as_ref(), &paint, Default::default(), None);
    }
    egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], out.data())
}
impl Editor {
    // Coalesce navigation while one raster is in flight. Keep the previous
    // frame aligned to the live camera. Never reuse it for a changed layer set.
    fn draw_films(&mut self, ui: &Ui, painter: &egui::Painter, view: View) {
        if let Some(worker) = &self.render {
            match worker.try_recv() {
                Ok((old, styles, image)) => {
                    if styles == self.styles {
                        let texture = ui
                            .ctx()
                            .load_texture("CAM films", image, Default::default());
                        self.image = Some((old, styles, texture));
                    }
                    self.render = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.render = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => (),
            }
        }
        if self.render.is_none()
            && self
                .image
                .as_ref()
                .is_none_or(|(old, styles, _)| *old != view || styles != &self.styles)
        {
            let (tx, rx) = std::sync::mpsc::channel();
            self.render = Some(rx);
            let data = self.data.clone();
            let styles = self.styles.clone();
            std::thread::spawn(move || {
                let image = render(view, &data, &styles);
                let _ = tx.send((view, styles, image));
            });
        }
        if self.render.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(30));
        }
        painter.rect_filled(view.rect, 0., Color32::from_rgb(17, 23, 32));
        if let Some((old, styles, texture)) = &self.image
            && styles == &self.styles
        {
            let ratio = view.camera.scale / old.camera.scale;
            let center = view.rect.center()
                + (old.camera.center - view.camera.center) * Vec2::new(1., -1.) * view.camera.scale;
            painter.image(
                texture.id(),
                Rect::from_center_size(center, old.rect.size() * ratio),
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                Color32::WHITE,
            );
        }
        if self.render.is_some() {
            painter.text(
                view.rect.left_top() + Vec2::splat(6.),
                egui::Align2::LEFT_TOP,
                "Rendering films…",
                egui::FontId::proportional(13.),
                Color32::WHITE,
            );
        }
    }
    fn fit(&self, rect: Rect) -> Camera {
        let mut bounds = Rect::NOTHING;
        for l in &self.data.layers {
            for f in &l.features {
                let (a, b) = f.bounds(l);
                bounds.extend_with(mm(a).to_pos2());
                bounds.extend_with(mm(b).to_pos2());
            }
        }
        if !bounds.is_finite() {
            bounds = Rect::from_center_size(Pos2::ZERO, Vec2::splat(20.))
        }
        Camera {
            vertical: -1.,
            center: bounds.center().to_vec2(),
            scale: (rect.size() / bounds.size().max(Vec2::splat(0.1)))
                .min_elem()
                .clamp(0.05, 1000.)
                * 0.9,
        }
    }
    fn pick(&self, view: View, pos: Pos2) -> Point {
        let world = view.world_mm(pos) * MM as f32;
        let mut point = Point(world.x as i64, world.y as i64);
        if self.snap && matches!(self.mode, Mode::Measure(_)) {
            let mut distance = 8.;
            for (l, s) in self.data.layers.iter().zip(&self.styles) {
                if !s.on || l.features.is_empty() {
                    continue;
                }
                for (i, f) in l.features.iter().enumerate() {
                    if f.clear {
                        continue;
                    }
                    let mut test = |p| {
                        let d = pos.distance(screen(view, p));
                        if d < distance
                            && !l.features[i + 1..]
                                .iter()
                                .any(|f| f.clear && f.contains(l, p))
                        {
                            point = p;
                            distance = d
                        }
                    };
                    match &f.kind {
                        Kind::Slot(a, b) | Kind::Stroke(a, b) => {
                            test(*a);
                            test(*b);
                            test(a.midpoint(*b))
                        }
                        Kind::Region(points) => points.iter().copied().for_each(test),
                        _ => test(f.kind.center()),
                    }
                }
            }
        }
        point
    }
    fn query(&mut self, p: Point) {
        let mut hits = vec![];
        for (i, (l, s)) in self.data.layers.iter().zip(&self.styles).enumerate() {
            if s.on {
                hits.extend(l.candidates(p).into_iter().map(|j| (i, j)))
            }
        }
        self.nets.highlight = None;
        self.nets.marker = None;
        if self.mode == Mode::Net {
            hits.retain(|m| {
                self.nets
                    .extraction
                    .as_ref()
                    .and_then(|e| e.group_at(*m, p))
                    .is_some()
            });
            if self
                .data
                .layers
                .iter()
                .zip(&self.assignments)
                .any(|(l, a)| a.role == Role::Nonplated && !l.candidates(p).is_empty())
            {
                hits.clear()
            }
        }
        self.empty = hits.is_empty();
        self.selected = None;
        if self.empty {
            self.cycle = None;
            return;
        }
        hits.sort_by_key(|(i, _)| *i != self.current);
        let k = self
            .cycle
            .filter(|(q, _, n)| *q == p && *n == hits.len())
            .map_or(0, |(_, k, n)| (k + 1) % n);
        self.selected = Some(hits[k]);
        if self.mode == Mode::Net {
            self.nets.highlight = self
                .nets
                .extraction
                .as_ref()
                .and_then(|e| e.group_at(hits[k], p));
        }
        self.cycle = Some((p, k, hits.len()));
    }
    pub(super) fn canvas(&mut self, ui: &mut Ui, wheel: &WheelBindings) {
        ui.label(match self.mode {
            Mode::Idle => "Q  Query object    Shift+M  Measure    Ctrl+PgDn  Fit",
            Mode::Net => "Query Net · click visible copper · Esc to stop",
            Mode::Query => "Query Object · click again to cycle · Esc to stop",
            Mode::Measure(None) => "Point to Point · choose start · Esc to stop",
            Mode::Measure(Some(_)) => "Point to Point · choose end · Esc to stop",
        });
        let (rect, response) = ui.allocate_exact_size(
            ui.available_size().max(Vec2::splat(1.)),
            egui::Sense::click_and_drag(),
        );
        let mut camera = self.camera.unwrap_or_else(|| self.fit(rect));
        if response.dragged_by(PointerButton::Secondary)
            || response.dragged_by(PointerButton::Middle)
        {
            camera.pan(response.drag_delta())
        }
        if let Some(pos) = response.hover_pos() {
            ui.input(|i| {
                wheel.navigate(&mut camera, rect, pos, &i.events);
                if i.key_pressed(Key::PageUp) {
                    camera.zoom_at(rect, pos, 1.5)
                }
                if i.key_pressed(Key::PageDown) && !i.modifiers.ctrl {
                    camera.zoom_at(rect, pos, 1. / 1.5)
                }
            });
        }
        self.camera = Some(camera);
        let view = View {
            pcb_origin: None,
            rect,
            camera,
        };
        let painter = ui.painter_at(rect);
        self.draw_films(ui, &painter, view);
        let stroke = egui::Stroke::new(1.5, Color32::YELLOW);
        if let Some(p) = self.nets.marker {
            painter.circle_stroke(screen(view, p), 16., stroke);
        }
        if let Some(k) = self.nets.highlight
            && let Some(e) = &self.nets.extraction
        {
            for (i, area) in &e.contours[k] {
                if self.styles[*i].on {
                    for ring in area {
                        painter.add(egui::Shape::closed_line(
                            ring.iter().map(|&p| screen(view, p)).collect(),
                            stroke,
                        ));
                    }
                }
            }
            for &(i, j) in &e.groups[k] {
                if self.styles[i].on && self.data.layers[i].drill {
                    painter.circle_stroke(
                        screen(view, self.data.layers[i].features[j].kind.center()),
                        7.,
                        stroke,
                    );
                }
            }
        }
        if let Some((i, j)) = self.selected {
            let f = &self.data.layers[i].features[j];
            painter.circle_stroke(screen(view, f.kind.center()), 10., stroke);
        }
        if let Some(pos) = response.hover_pos() {
            let p = self.pick(view, pos);
            match self.mode {
                Mode::Query | Mode::Net => {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    if response.clicked() {
                        self.query(p)
                    }
                }
                Mode::Measure(start) => {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                    let target = screen(view, p);
                    painter.circle_stroke(target, 4., stroke);
                    if let Some(a) = start {
                        painter.line_segment([screen(view, a), target], stroke);
                    }
                    if response.clicked() {
                        self.selected = None;
                        self.cycle = None;
                        self.empty = false;
                        if let Some(a) = start {
                            self.measurements.push((a, p));
                            self.mode = Mode::Measure(None)
                        } else {
                            self.mode = Mode::Measure(Some(p))
                        }
                    }
                }
                Mode::Idle => (),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlay_and_query_respect_clear_refill_visibility_and_duplicate_ids() {
        let folder = tempfile::tempdir().unwrap();
        let base = "%FSLAX43Y43*%\n%MOMM*%\n%LPD*%\n%ADD10C,4*%\n%ADD11C,2*%\n%ADD12C,0.5*%\nG01*\nD10*\nX0Y0D03*\n";
        std::fs::write(
            folder.path().join("bottom_copper.gbr"),
            format!("{base}X0Y0D03*\nM02*"),
        )
        .unwrap();
        std::fs::write(
            folder.path().join("top_copper.gbr"),
            format!("{base}%LPC*%\nD11*\nX0Y0D03*\n%LPD*%\nD12*\nX0Y0D03*\nM02*"),
        )
        .unwrap();
        let data = Snapshot::load(&plan(folder.path()).unwrap(), Input::Gerber, None).unwrap();
        let mut e = Editor {
            data: Arc::new(data),
            styles: vec![
                Style {
                    on: true,
                    color: Color32::BLUE,
                },
                Style {
                    on: true,
                    color: Color32::RED,
                },
            ],
            ..Default::default()
        };
        let view = View {
            pcb_origin: None,
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.)),
            camera: Camera {
                center: Vec2::ZERO,
                vertical: -1.,
                scale: 20.,
            },
        };
        let image = render(view, &e.data, &e.styles);
        assert!(image[(50, 50)].r() > image[(50, 50)].b());
        assert!(image[(60, 50)].b() > image[(60, 50)].r());
        for expected in [(0, 1), (0, 0), (1, 2), (0, 1)] {
            e.query(Point(0, 0));
            assert_eq!(e.selected, Some(expected));
        }
        e.styles[0].on = false;
        e.query(Point(MM / 2, 0));
        assert!(e.empty);
        e.mode = Mode::Measure(None);
        e.snap = true;
        assert_eq!(e.pick(view, Pos2::new(54., 51.)), Point(0, 0));
        e.styles[1].on = false;
        assert_ne!(e.pick(view, Pos2::new(54., 51.)), Point(0, 0));
        assert!(!e.dismiss());
        assert!(e.dismiss());
    }
}
