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
