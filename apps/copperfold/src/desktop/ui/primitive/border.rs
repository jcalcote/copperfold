use super::super::board_shape::{edge_at, rejoin};
use super::*;
impl Editor {
    pub(super) fn round_or_miter(&self, o: &mut Primitive, i: usize, at: Point) {
        let n = o.points.len();
        let b = o.points[i];
        let r = b.x.abs_diff(at.x).max(b.y.abs_diff(at.y)) as i64;
        o.corner_radii.resize(n, 0);
        if self.corner == 2 {
            o.corner_radii[i] = r;
            return;
        }
        let trim = |a: Point| {
            let (x, y) = ((a.x - b.x) as f64, (a.y - b.y) as f64);
            let t = r as f64 / x.hypot(y);
            (t < 1.).then_some(Point::new(
                b.x + (x * t).round() as i64,
                b.y + (y * t).round() as i64,
            ))
        };
        if let (Some(a), Some(c)) = (trim(o.points[(i + n - 1) % n]), trim(o.points[(i + 1) % n])) {
            o.points.splice(i..=i, [a, c]);
            o.corner_radii.splice(i..=i, [0, 0]);
        } else {
            o.points.clear()
        }
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn cutout_actions(&mut self, ui: &mut egui::Ui) {
        if self
            .primitive
            .original
            .as_ref()
            .is_some_and(|o| o.kind == Kind::Cutout && !o.locked)
        {
            ui.menu_button("Polygon Actions", |ui| {
                if ui.button("Modify Polygon Border").clicked() {
                    self.primitive.border = Some(Vec::new());
                    self.status =
                        "Click the cutout border, new vertices, then rejoin the border".into();
                    ui.close()
                }
            });
        }
    }
    pub(super) fn modify_border(&mut self, r: &egui::Response, p: &egui::Painter, v: &View) {
        if r.secondary_clicked() {
            self.primitive = Default::default();
            return;
        }
        let Some(pos) = r.hover_pos() else { return };
        let mut o = self.primitive.original.clone().unwrap();
        let border = edge_at(&o.points, v, pos, self.grid);
        let at = border.map_or_else(|| v.native(pos, self.grid), |(_, q)| q);
        let path = self.primitive.border.as_mut().unwrap();
        p.add(egui::Shape::line(
            path.iter().chain([&at]).map(|q| v.screen(*q)).collect(),
            Stroke::new(2., Color32::YELLOW),
        ));
        p.circle_filled(v.screen(at), 4., Color32::LIGHT_GREEN);
        if !r.clicked() {
            return;
        }
        if path.is_empty() {
            let Some((i, _)) = border else {
                self.status = "Start on the cutout border".into();
                return;
            };
            self.primitive.vertex = Some(i)
        } else if let Some((end, _)) = border {
            let mut next = path.clone();
            next.push(at);
            if let Some(points) = rejoin(&o.points, self.primitive.vertex.unwrap(), end, &next) {
                if !o.corner_radii.is_empty() {
                    o.corner_radii = points
                        .iter()
                        .map(|q| {
                            o.points
                                .iter()
                                .position(|p| p == q)
                                .map_or(0, |i| o.corner_radii[i])
                        })
                        .collect()
                }
                o.points = points;
                self.commit_primitive(Some(o.id), Some(o));
            } else {
                self.status = "Invalid border · choose a different point".into()
            }
            return;
        }
        path.push(at)
    }
}
