use super::*;
use gestures::{Options, Style::*};

#[derive(Default)]
pub(super) struct Edge {
    last: Option<f64>,
    elapsed: f32,
    held: f32,
    pub(super) cursor: Option<Pos2>,
    recorded: bool,
}

fn step(options: &Options, shift: bool, held: f32, depth: f32) -> f32 {
    let [lo, hi] = options
        .bounds()
        .unwrap_or([0, 0])
        .map(|n| n as f32 / NATIVE_PER_MM);
    let ratio = match options.style {
        Accelerate if shift => held.min(1.),
        Decelerate if !shift => 1.,
        Decelerate => 1. - held.min(1.),
        Ballistic if !shift => depth,
        _ => f32::from(shift),
    };
    lo + (hi - lo) * ratio
}

fn occupied(s: &ProjectState) -> impl Fn(&View, Pos2) -> bool + '_ {
    move |v, p| {
        let area = Rect::from_center_size(p, Vec2::splat(96.));
        let nearby = |q| area.contains(v.screen(q));
        let crosses = |a, b| area.intersects(Rect::from_two_pos(v.screen(a), v.screen(b)));
        s.pcb.components.iter().any(|c| nearby(c.position))
            || s.pcb.vias.iter().any(|c| nearby(c.position))
            || s.pcb
                .tracks
                .iter()
                .any(|c| c.vertices.windows(2).any(|w| crosses(w[0], w[1])))
            || s.pcb.board.outline.windows(2).any(|w| crosses(w[0], w[1]))
    }
}

impl Edge {
    pub(super) fn update(
        &mut self,
        ui: &egui::Ui,
        v: View,
        p: Pos2,
        opt: &Options,
        s: &ProjectState,
    ) -> Vec2 {
        let rect = v.rect;
        let edge = rect.shrink(14.);
        if !edge.is_positive() || edge.contains(p) {
            *self = Self::default();
            return Vec2::ZERO;
        }
        // Re-arm only after returning inside the band. A stationary
        // physical pointer must never cause another jump.
        if self.cursor.is_some() {
            return Vec2::ZERO;
        }
        let (time, shift, click) = ui.input(|i| {
            (
                i.time,
                i.modifiers.shift,
                i.pointer.any_pressed() || i.pointer.any_released(),
            )
        });
        if click {
            return Vec2::ZERO;
        }
        let delta = edge.clamp(p) - p;
        let dir = delta.normalized();
        let dt = self
            .last
            .replace(time)
            .map_or(0., |last| (time - last).clamp(0., 0.05) as f32);
        self.held = if shift { self.held + dt } else { 0. };
        self.elapsed += dt;
        let pcb = v.pcb_origin.is_some();
        let scale = v.camera.scale;
        let cap = rect.size().min_elem() * 0.4;
        let distance =
            || (step(opt, shift, self.held, (delta.length() / 14.).min(1.)) * scale).min(cap);
        if opt.style == Center {
            self.cursor = Some(rect.center());
            ui.ctx().request_repaint();
            return if pcb {
                rect.center() - p
            } else {
                dir * distance()
            };
        }
        ui.ctx().request_repaint();
        if opt.style == Adaptive {
            let unit = if opt.mils {
                0.0254 * scale
            } else {
                1. / ui.ctx().pixels_per_point()
            };
            let speed = opt.speed().unwrap_or_default() * unit;
            let factor = if occupied(s)(&v, p) { 1. } else { 0.25 };
            return dir * (speed * factor * dt).min(cap);
        }
        let interval = if pcb {
            0.125
        } else {
            1. / (2. + 0.1 * f32::from(opt.rate))
        };
        if self.elapsed < interval {
            return Vec2::ZERO;
        }
        self.elapsed -= interval;
        dir * distance()
    }
    pub(super) fn apply(&mut self, camera: &mut Camera, history: &mut ZoomHistory, delta: Vec2) {
        if delta != Vec2::ZERO {
            if !self.recorded {
                history.remember(*camera, false);
                self.recorded = true;
            }
            camera.pan(delta);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mouse_bounds_ramps_release_and_depth() {
        let mut o = Options::new(true);
        o.steps = ["1 mm".into(), "4 mm".into()];
        for (style, normal, start, end) in [
            (Fixed, 1., 4., 4.),
            (Accelerate, 1., 1., 4.),
            (Decelerate, 4., 4., 1.),
            (Ballistic, 2.5, 4., 4.),
        ] {
            o.style = style;
            for (held, shift, expected) in [
                (0., false, normal),
                (0., true, start),
                (0.5, true, (start + end) / 2.),
                (3., true, end),
                (0., false, normal),
            ] {
                assert!(
                    (step(&o, shift, held, 0.5) - expected).abs() < 0.0001,
                    "{style:?}"
                );
            }
        }
        assert!(step(&o, false, 0., 0.2) < step(&o, false, 0., 0.8));
    }
    #[test]
    fn mouse_adaptive_units_corners_vacancy_and_long_frame() {
        let ctx = egui::Context::default();
        let mut options = Options::new(true);
        let mut s = eda_engine::fixture::power_io();
        s.pcb.board.outline = vec![
            Point::default(),
            Point::new(2000000, 0),
            Point::new(0, 2000000),
        ];
        let mut v = View {
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.)),
            camera: Camera {
                vertical: -1.,
                center: Vec2::splat(-1000.),
                scale: 10.,
            },
            pcb_origin: Some(Point::default()),
        };
        let p = Pos2::new(999., 1.);
        let run = |v: View, o: &Options, dt: f64| {
            let mut result = Vec2::ZERO;
            ctx.run_ui(egui::RawInput::default(), |ui| {
                let mut edge = Edge {
                    last: Some(ui.input(|i| i.time) - dt),
                    ..Default::default()
                };
                result = edge.update(ui, v, p, o, &s);
            })
            .textures_delta
            .clear();
            result
        };
        let vacant = run(v, &options, 0.04);
        assert!(vacant.x < 0. && vacant.y > 0. && (vacant.length() - 12.).abs() < 0.001);
        v.camera.scale *= 2.;
        assert!((run(v, &options, 0.04).length() - 12.).abs() < 0.001);
        assert!((run(v, &options, 10.).length() - 15.).abs() < 0.001);
        options.mils = true;
        let a = run(v, &options, 0.04);
        v.camera.scale *= 2.;
        assert!((run(v, &options, 0.04).length() - 2. * a.length()).abs() < 0.001);
        options.mils = false;
        v.camera.center_on(s.pcb.board.outline[0]);
        v.camera.pan(p - v.rect.center());
        assert!((run(v, &options, 0.04).length() - 48.).abs() < 0.001);
        options.style = Center;
        let before = v.world_mm(p);
        let mut history = ZoomHistory::default();
        let mut edge = Edge::default();
        let delta = run(v, &options, 0.04);
        edge.apply(&mut v.camera, &mut history, delta);
        assert!((v.camera.center - before).length() < 0.0001);
        edge.apply(&mut v.camera, &mut history, delta);
        assert_eq!(history.views.len(), 1);
    }
}
