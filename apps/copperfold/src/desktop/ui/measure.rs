use super::*;

#[derive(Default)]
pub(super) struct Measurement {
    pub readings: Vec<(Point, Point)>,
    pub visible: Vec<(Point, Point)>,
    pub result: Option<(Point, Point)>,
    start: Option<Point>,
    end: Option<Point>,
}
impl Measurement {
    pub(super) fn clear_marks(&mut self) {
        self.start = None;
        self.end = None;
        self.visible.clear();
        self.result = None;
    }
}
pub(super) fn distances(start: Point, end: Point, mils: bool) -> String {
    let factor = if mils { 0.0001 } else { 0.00000254 };
    let unit = if mils { "mil" } else { "mm" };
    let dx = (end.x as f64 - start.x as f64) * factor;
    let dy = (end.y as f64 - start.y as f64) * factor;
    format!("{:.3} {unit}   ΔX {dx:.3}   ΔY {dy:.3}", dx.hypot(dy))
}

impl DesktopApp {
    pub(super) fn distance_dialog(&mut self, ctx: &egui::Context) {
        let Some((a, b)) = self.measurement.result else {
            return;
        };
        let text = format!(
            "Measure Distance\n{}\n{}",
            distances(a, b, false),
            distances(a, b, true)
        );
        let modal = crate::desktop::surface::dialog(ctx, "measure_distance").show(ctx, |ui| {
            ui.heading("Measure Distance");
            ui.monospace(distances(a, b, false));
            ui.monospace(distances(a, b, true));
            ui.horizontal(|ui| {
                if ui.button("Copy    Ctrl+C").clicked()
                    || ui.input(|i| {
                        i.events.iter().any(|e| matches!(e, egui::Event::Copy))
                            || i.modifiers.command && i.key_pressed(egui::Key::C)
                    })
                {
                    ctx.copy_text(text.clone());
                }
                if ui.button("OK").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    ui.close();
                }
            });
        });
        if modal.should_close() {
            self.measurement.result = None;
        }
    }

    pub(super) fn start_measurement(&mut self) {
        self.reset_editor_interaction();
        self.tool = Tool::Measure;
        self.measurement.start = None;
        self.measurement.end = None;
        self.status = "Click the first measurement point".into();
    }
    pub(super) fn measure_canvas(
        &mut self,
        response: &egui::Response,
        painter: &egui::Painter,
        view: &View,
        state: &ProjectState,
    ) {
        if self.measurement.result.is_some() {
            return;
        }
        if response.secondary_clicked() {
            self.tool = Tool::Select;
            self.measurement.start = None;
            self.measurement.end = None;
            return;
        }
        let point = response.hover_pos().map(|cursor| {
            let pointer = view.native(cursor, 0.);
            eda_engine::geometry::lands(state)
                .iter()
                .filter(|c| {
                    c.layers & self.pick_mask() != 0
                        && eda_engine::geometry::separation(
                            c.shape,
                            eda_engine::geometry::Shape::Circle(pointer.into(), 0.),
                        ) == 0.
                })
                .map(|c| c.shape.center())
                .min_by_key(|p| {
                    p.x.abs_diff(pointer.x)
                        .saturating_add(p.y.abs_diff(pointer.y))
                })
                .or_else(|| {
                    self.route_target(state, view, cursor)
                        .map(|hit| hit.position)
                })
                .unwrap_or_else(|| view.native(cursor, self.grid))
        });
        if (response.clicked()
            || !response.ctx.text_edit_focused()
                && response
                    .ctx
                    .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)))
            && let Some(p) = point
        {
            if let (Some(start), None) = (self.measurement.start, self.measurement.end) {
                self.measurement.end = Some(p);
                self.measurement.readings.push((start, p));
                self.measurement.visible.push((start, p));
                self.measurement.result = Some((start, p));
            } else {
                self.measurement.start = Some(p);
                self.measurement.end = None;
            }
        }
        let Some(start) = self.measurement.start else {
            return;
        };
        let Some(end) = self.measurement.end.or(point) else {
            return;
        };
        self.status = self.reading(painter, view, start, end);
    }
    pub(super) fn paint_readings(&self, painter: &egui::Painter, view: &View) {
        for &(a, b) in &self.measurement.visible {
            self.reading(painter, view, a, b);
        }
    }
    fn reading(&self, painter: &egui::Painter, view: &View, start: Point, end: Point) -> String {
        let (a, b) = (view.screen(start), view.screen(end));
        let ink = Color32::from_rgb(113, 237, 255);
        let corner = Pos2::new(b.x, a.y);
        painter.line_segment([a, corner], Stroke::new(1., ink));
        painter.line_segment([corner, b], Stroke::new(1., ink));
        painter.line_segment([a, b], Stroke::new(1.5, Color32::YELLOW));
        for p in [a, b] {
            painter.circle_stroke(p, 5., Stroke::new(1.5, ink));
        }
        let text = distances(start, end, self.pcb_grid_mils);
        let result = text.clone();
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(14.), ink);
        let origin = a.lerp(b, 0.5) + Vec2::new(4., 5.);
        painter.rect_filled(
            Rect::from_min_size(origin, galley.size()).expand(2.),
            2.,
            Color32::BLACK,
        );
        painter.galley(origin, galley, ink);
        result
    }
}

impl DesktopApp {
    pub(super) fn measure_primitives(
        &mut self,
        r: &egui::Response,
        painter: &egui::Painter,
        view: &View,
        state: &ProjectState,
    ) {
        use eda_engine::geometry::{copper, gap_position, separation};
        if r.secondary_clicked() {
            self.reset_editor_interaction();
            return;
        }
        if r.clicked()
            && let Some(at) = r.interact_pointer_pos()
        {
            let candidates = self.pick_candidates(state, view, at);
            if let Some(item) = candidates
                .into_iter()
                .find(|(id, _)| !state.pcb.components.iter().any(|c| c.id == *id))
            {
                if self.primitive_pair.len() == 2 {
                    self.primitive_pair.clear();
                }
                if self
                    .primitive_pair
                    .first()
                    .is_none_or(|(id, _)| *id != item.0)
                {
                    self.primitive_pair.push(item);
                }
            }
        }
        if let Some((id, label)) = self.primitive_pair.first() {
            if let Some(at) = object_position(state, Tab::Pcb, *id) {
                painter.circle_stroke(view.screen(at), 7., Stroke::new(1.5, Color32::LIGHT_BLUE));
            }
            self.status = format!("{label} · click the second primitive");
        }
        let [a, b] = self.primitive_pair.as_slice() else {
            return;
        };
        let shapes = copper(state);
        let mut best = None;
        for left in shapes.iter().filter(|s| s.object_id == a.0) {
            for right in shapes.iter().filter(|s| s.object_id == b.0) {
                let gap = separation(left.shape, right.shape);
                if best.is_none_or(|(d, _, _)| gap < d) {
                    best = Some((gap, left.shape, right.shape));
                }
            }
        }
        if let Some((gap, left, right)) = best {
            let (factor, unit) = if self.pcb_grid_mils {
                (0.0001, "mil")
            } else {
                (0.00000254, "mm")
            };
            let text = format!("XY clearance {:.3} {unit}", gap * factor);
            let at = view.screen(gap_position(left, right));
            painter.circle_stroke(at, 6., Stroke::new(2., Color32::LIGHT_BLUE));
            painter.text(
                at + Vec2::new(9., 0.),
                egui::Align2::LEFT_CENTER,
                &text,
                egui::FontId::proportional(14.),
                Color32::LIGHT_BLUE,
            );
            self.status = format!("{} ↔ {} · {text}", a.1, b.1);
        } else {
            self.primitive_pair.clear();
            self.status = "Measured object changed. Pick two primitives again.".into();
        }
    }
}

#[test]
fn distance_recall_retains_signed_deltas_after_clearing_canvas() {
    let pair = (Point::new(10, 1_000_000), Point::new(10, 0));
    let mut m = Measurement {
        visible: vec![pair],
        readings: vec![pair],
        ..Default::default()
    };
    m.clear_marks();
    assert!(m.visible.is_empty());
    let (a, b) = m.readings[0];
    assert_eq!(
        distances(a, b, true),
        "100.000 mil   ΔX 0.000   ΔY -100.000"
    );
    assert_eq!(distances(a, b, false), "2.540 mm   ΔX 0.000   ΔY -2.540");
}
