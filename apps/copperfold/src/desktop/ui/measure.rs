use super::*;

#[derive(Default)]
pub(super) struct Measurement {
    start: Option<Point>,
    end: Option<Point>,
}
impl DesktopApp {
    pub(super) fn start_measurement(&mut self) {
        self.reset_editor_interaction();
        self.tool = Tool::Measure;
        self.measurement = Default::default();
        self.status = "Click the first measurement point".into();
    }
    pub(super) fn measure_canvas(
        &mut self,
        response: &egui::Response,
        painter: &egui::Painter,
        view: &View,
        state: &ProjectState,
    ) {
        if response.secondary_clicked() {
            self.tool = Tool::Select;
            self.measurement = Default::default();
            return;
        }
        let point = response.hover_pos().map(|cursor| {
            self.route_target(state, view, cursor)
                .map(|hit| hit.position)
                .unwrap_or_else(|| view.native(cursor, self.grid))
        });
        if response.clicked()
            && let Some(p) = point
        {
            if self.measurement.start.is_none() || self.measurement.end.is_some() {
                self.measurement.start = Some(p);
                self.measurement.end = None;
            } else {
                self.measurement.end = Some(p);
            }
        }
        let Some(start) = self.measurement.start else {
            return;
        };
        let Some(end) = self.measurement.end.or(point) else {
            return;
        };
        let (a, b) = (view.screen(start), view.screen(end));
        let ink = Color32::from_rgb(113, 237, 255);
        painter.line_segment([a, b], Stroke::new(1.5, ink));
        for p in [a, b] {
            painter.circle_stroke(p, 5., Stroke::new(1.5, ink));
        }
        let factor = if self.pcb_grid_mils {
            0.0001
        } else {
            0.00000254
        };
        let unit = if self.pcb_grid_mils { "mil" } else { "mm" };
        let dx = (end.x as f64 - start.x as f64) * factor;
        let dy = (end.y as f64 - start.y as f64) * factor;
        let text = format!("{:.3} {unit}   ΔX {dx:.3}   ΔY {dy:.3}", dx.hypot(dy));
        self.status = text.clone();
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(14.), ink);
        let origin = a.lerp(b, 0.5) + Vec2::new(4., 5.);
        painter.rect_filled(
            Rect::from_min_size(origin, galley.size()).expand(2.),
            2.,
            Color32::BLACK,
        );
        painter.galley(origin, galley, ink);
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
