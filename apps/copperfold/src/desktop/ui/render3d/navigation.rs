use super::*;
use std::f64::consts::{FRAC_PI_2, PI};

fn rotate(a: &mut V, b: &mut V, angle: f64) {
    let (s, c) = angle.sin_cos();
    for (x, y) in a.iter_mut().zip(b) {
        (*x, *y) = (c * *x + s * *y, c * *y - s * *x);
    }
}
impl Camera {
    pub(super) fn axes(self) -> [V; 3] {
        let (s, k) = self.yaw.sin_cos();
        let (a, d) = self.tilt.sin_cos();
        let mut right = [k, -s, 0.];
        let mut up = [s * d, k * d, a];
        rotate(&mut right, &mut up, self.roll);
        [right, up, [-s * a, -k * a, d]]
    }
    // Compose in viewport axes, so horizontal orbit also works from directly above.
    pub(in super::super) fn orbit(&mut self, horizontal: f64, vertical: f64, roll: f64) {
        let [mut right, mut up, mut front] = self.axes();
        rotate(&mut right, &mut front, horizontal);
        rotate(&mut up, &mut front, -vertical);
        rotate(&mut right, &mut up, roll);
        let planar = front[0].hypot(front[1]);
        self.tilt = planar.atan2(front[2]);
        if planar < 1e-12 {
            self.yaw = 0.;
            self.roll = right[1].atan2(right[0]) * front[2].signum();
        } else {
            self.yaw = (-front[0]).atan2(-front[1]);
            self.roll = right[2].atan2(up[2]);
        }
    }
    pub(in super::super) fn snap(&mut self) {
        let [right, up, front] = self.axes();
        let [x, y, z] = front;
        self.tilt = if z.abs() >= x.abs().max(y.abs()) {
            if z >= 0. { 0. } else { PI }
        } else {
            FRAC_PI_2
        };
        self.yaw = if self.tilt == FRAC_PI_2 {
            ((-x).atan2(-y) / FRAC_PI_2).round() * FRAC_PI_2
        } else {
            0.
        };
        self.roll = 0.;
        let [r, u, _] = self.axes();
        let angle = (dot(right, u) - dot(up, r)).atan2(dot(right, r) + dot(up, u));
        self.roll = (angle / FRAC_PI_2).round() * FRAC_PI_2;
    }
    pub(in super::super) fn zoom_at(&mut self, at: Vec2, factor: f64) {
        let old = self.zoom;
        self.zoom = (old * factor).clamp(0.05, 100.);
        self.pan = at + (self.pan - at) * (self.zoom / old) as f32;
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Handle {
    Free,
    Horizontal,
    Vertical,
    Ring,
}
impl Handle {
    fn at(d: Vec2) -> Self {
        if d.length() < 12. {
            Self::Free
        } else if d.length() >= 49. {
            Self::Ring
        } else if d.x.abs() > d.y.abs() {
            Self::Horizontal
        } else {
            Self::Vertical
        }
    }
    fn paint(self, paint: &egui::Painter, center: Pos2) {
        let stroke = |h| {
            if self == h {
                Stroke::new(4., Color32::GOLD)
            } else {
                Stroke::new(2., Color32::WHITE)
            }
        };
        paint.circle(
            center,
            57.,
            Color32::from_rgba_unmultiplied(35, 100, 170, 110),
            stroke(Self::Ring),
        );
        paint.circle_filled(center, 8., stroke(Self::Free).color);
        for (handle, axis) in [(Self::Horizontal, Vec2::X), (Self::Vertical, Vec2::Y)] {
            for d in [axis, -axis] {
                paint.arrow(center + d * 12., d * 32., stroke(handle));
            }
        }
    }
}

struct Drag {
    press: Pos2,
    previous: Pos2,
    zoom: bool,
}
#[derive(Default)]
pub(in super::super) struct Navigation {
    pub fit: bool,
    pub transfer: Option<super::super::Camera>,
    pub blocked: bool,
    sphere: Option<(Pos2, V)>,
    handle: Option<Handle>,
    drag: Option<Drag>,
    cancelled: bool,
}
impl Navigation {
    pub(in super::super) fn reset(&mut self) {
        self.sphere = None;
        self.handle = None;
        self.drag = None;
        self.cancelled = true;
    }
    pub(super) fn paint(&self, ui: &egui::Ui, rect: Rect) {
        if let Some((center, _)) = self.sphere {
            let handle = self.handle.unwrap_or_else(|| {
                Handle::at(ui.input(|i| i.pointer.latest_pos()).unwrap_or(center) - center)
            });
            handle.paint(&ui.painter().with_clip_rect(rect), center);
        }
    }
    pub(super) fn input(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        c: &mut Camera,
        b: Bounds,
        size: [usize; 2],
        ratio: f32,
    ) {
        let rect = r.rect;
        let (shift, ctrl, stop, down, press) = ui.input(|i| {
            (
                i.modifiers.shift,
                i.modifiers.ctrl,
                !i.focused || i.key_pressed(egui::Key::Escape),
                i.pointer.any_down(),
                i.pointer.press_origin(),
            )
        });
        if stop
            || self.blocked
            || !ui.is_enabled()
            || ui.ctx().text_edit_focused()
            || egui::Popup::is_any_open(ui.ctx())
            || ui.memory(|m| m.top_modal_layer().is_some())
        {
            self.reset();
            return;
        }
        if self.cancelled {
            self.cancelled = shift || down;
            if self.cancelled {
                return;
            }
        }
        let speed = PI / f64::from(rect.height().clamp(360., 1000.));
        let delta = r.drag_delta();
        let secondary = r.dragged_by(egui::PointerButton::Secondary);
        if !c.embedded {
            // A frame can contain the approach, press, drag and release. Response
            // deltas include the approach and omit motion on the release frame.
            let over = r.contains_pointer() || secondary || r.drag_stopped();
            ui.input(|i| {
                let mut cursor =
                    i.pointer.latest_pos().unwrap_or(rect.center()) - i.pointer.delta();
                for event in &i.events {
                    use egui::Event;
                    match *event {
                        Event::ModifiersChanged(m) => {
                            if !m.shift {
                                self.sphere = None;
                                if self.handle.take().is_some() {
                                    self.drag = None;
                                }
                            } else if over && rect.contains(cursor) && self.sphere.is_none() {
                                self.sphere = Some((
                                    cursor,
                                    Transform::new(*c, b, size)
                                        .board_pivot((cursor - rect.min) * ratio, b),
                                ));
                            }
                            continue;
                        }
                        Event::PointerButton {
                            button: egui::PointerButton::Secondary,
                            pos,
                            pressed: true,
                            modifiers,
                        } => {
                            cursor = pos;
                            if over && rect.contains(pos) {
                                self.drag = Some(Drag {
                                    press: pos,
                                    previous: pos,
                                    zoom: modifiers.ctrl,
                                });
                                if modifiers.shift {
                                    let (center, _) = *self.sphere.get_or_insert_with(|| {
                                        (
                                            pos,
                                            Transform::new(*c, b, size)
                                                .board_pivot((pos - rect.min) * ratio, b),
                                        )
                                    });
                                    self.handle = Some(Handle::at(pos - center));
                                }
                            }
                            continue;
                        }
                        Event::PointerMoved(p)
                        | Event::PointerButton {
                            button: egui::PointerButton::Secondary,
                            pos: p,
                            pressed: false,
                            ..
                        } => cursor = p,
                        Event::PointerGone => {
                            self.reset();
                            break;
                        }
                        _ => continue,
                    }
                    let Some(drag) = &mut self.drag else {
                        continue;
                    };
                    let delta = cursor - drag.previous;
                    drag.previous = cursor;
                    if delta != Vec2::ZERO {
                        if let (Some(handle), Some((center, pivot))) = (self.handle, self.sphere) {
                            let before = Transform::new(*c, b, size);
                            let dx = f64::from(delta.x) * speed;
                            let dy = f64::from(delta.y) * speed;
                            match handle {
                                Handle::Free => c.orbit(dx, dy, 0.),
                                Handle::Horizontal => c.orbit(dx, 0., 0.),
                                Handle::Vertical => c.orbit(0., dy, 0.),
                                Handle::Ring => {
                                    let d = cursor - center;
                                    let old = d - delta;
                                    if d.length() > 1. && old.length() > 1. {
                                        c.orbit(
                                            0.,
                                            0.,
                                            f64::from(old.x * d.y - old.y * d.x)
                                                .atan2(old.dot(d).into()),
                                        );
                                    }
                                }
                            }
                            let change = sub(
                                before.project(pivot),
                                Transform::new(*c, b, size).project(pivot),
                            );
                            c.pan += Vec2::new(change[0] as f32, change[1] as f32);
                        } else if drag.zoom {
                            c.zoom_at(
                                (drag.press - rect.center()) * ratio,
                                1.14f64.powf(-f64::from(delta.y) / 20.),
                            );
                        } else {
                            c.pan += delta * ratio;
                        }
                    }
                    if matches!(event, Event::PointerButton { pressed: false, .. }) {
                        self.drag = None;
                        self.handle = None;
                    }
                }
            });
            if shift
                && self.sphere.is_none()
                && let Some(p) = r.hover_pos()
            {
                self.sphere = Some((
                    p,
                    Transform::new(*c, b, size).board_pivot((p - rect.min) * ratio, b),
                ));
            }
        }
        let mut factor = 1.;
        let mut anchor = r.hover_pos().unwrap_or(rect.center());
        if r.dragged_by(egui::PointerButton::Primary) {
            c.orbit(f64::from(delta.x) * speed, f64::from(delta.y) * speed, 0.);
        } else if c.embedded && secondary {
            if ctrl {
                anchor = press.unwrap_or(anchor);
                factor = 1.14f64.powf(-f64::from(delta.y) / 20.);
            } else {
                c.pan += delta * ratio;
            }
        }
        if r.hovered() {
            ui.input(|i| {
                for event in &i.events {
                    match event {
                        egui::Event::MouseWheel {
                            delta,
                            modifiers,
                            unit,
                            ..
                        } => {
                            let d = *delta
                                * match unit {
                                    egui::MouseWheelUnit::Point => 1.,
                                    egui::MouseWheelUnit::Line => 32.,
                                    egui::MouseWheelUnit::Page => rect.height(),
                                };
                            if modifiers.ctrl || modifiers.command {
                                factor *= 1.14f64.powf(f64::from(d.y) / 32.);
                            } else if !c.embedded {
                                if modifiers.shift {
                                    c.pan.x += (d.y + d.x) * ratio;
                                } else {
                                    c.pan += d * ratio;
                                }
                            }
                        }
                        egui::Event::Key {
                            key: key @ (egui::Key::PageUp | egui::Key::PageDown),
                            pressed: true,
                            modifiers,
                            ..
                        } if !modifiers.command && !modifiers.ctrl && !modifiers.alt => {
                            let step = if modifiers.shift { 1.05 } else { 1.5 };
                            factor *= if *key == egui::Key::PageUp {
                                step
                            } else {
                                1. / step
                            };
                        }
                        _ => {}
                    }
                }
            });
        }
        if factor != 1. {
            c.zoom_at((anchor - rect.center()) * ratio, factor);
        }
    }
}

impl Frame {
    pub(in super::super) fn pan_step(&self, c: &mut Camera, dir: Vec2, mm: f64) {
        let z = self.t.board_pivot(
            Vec2::new(self.size[0] as f32, self.size[1] as f32) * 0.5,
            self.bounds,
        );
        c.pan += dir * (mm * self.t.scale * (1. + self.t.lens * self.t.project(z)[2])) as f32;
    }
    pub(in super::super) fn planar(&self) -> (super::super::Camera, bool) {
        let at = Vec2::new(self.size[0] as f32, self.size[1] as f32) * 0.5;
        let p = self.t.board_pivot(at, self.bounds);
        let fallback = p == self.t.center;
        let [r, _, f] = self.camera.axes();
        let depth = self.t.project([p[0], p[1], 0.])[2];
        let scale = self.t.scale * (1. + self.t.lens * depth) / f64::from(self.ratio);
        (
            super::super::Camera {
                center: Vec2::new(p[0] as f32, p[1] as f32),
                vertical: -1.,
                scale: (scale as f32).clamp(0.00005, 4000.),
            },
            fallback || r[0] < 0.999999 || f[2] < 0.999999,
        )
    }
}

impl Navigation {
    pub(super) fn prepare(
        &mut self,
        c: &mut Camera,
        b: Bounds,
        size: [usize; 2],
        ratio: f32,
        surfaces: &[Surface],
    ) {
        if let Some(view) = self.transfer.take() {
            c.yaw = 0.;
            c.tilt = 0.;
            c.roll = 0.;
            c.pan = Vec2::ZERO;
            c.zoom = 1.;
            let t = Transform::new(*c, b, size);
            let point = [f64::from(view.center.x), f64::from(view.center.y), 0.];
            c.zoom = (f64::from(view.scale * ratio) * (1. + t.lens * t.center[2]) / t.scale)
                .clamp(0.05, 100.);
            let [x, y, _] = sub(t.origin, Transform::new(*c, b, size).project(point));
            c.pan = Vec2::new(x as f32, y as f32);
            self.fit = false;
        }
        if std::mem::take(&mut self.fit) {
            c.pan = Vec2::ZERO;
            c.zoom = 1.;
            let t = Transform::new(*c, b, size);
            let mut reach = [0.; 2];
            for p in surfaces
                .iter()
                .filter(|s| s.opacity > 0. && c.show[s.layer as usize])
                .flat_map(|s| s.triangles.iter().flatten())
            {
                let d = sub(t.project(*p), t.origin);
                for i in 0..2 {
                    reach[i] = f64::max(reach[i], d[i].abs());
                }
            }
            for i in 0..2 {
                if reach[i] > 0. {
                    c.zoom = c.zoom.min(0.43 * size[i] as f64 / reach[i]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BOARD: Bounds = [[0., 0., -1.6], [50., 40., 0.]];
    const SIZE: [usize; 2] = [200, 150];

    #[test]
    fn sphere_axes_flip_and_snap() {
        for (d, expected) in [
            (Vec2::ZERO, Handle::Free),
            (Vec2::X * 30., Handle::Horizontal),
            (Vec2::Y * 30., Handle::Vertical),
            (Vec2::Y * 57., Handle::Ring),
        ] {
            assert_eq!(Handle::at(d), expected);
        }
        let mut c = Camera::default();
        c.orbit(0.4, 0.9, -1.);
        let axes = c.axes();
        c.orbit(0., PI, 0.);
        assert!(dot(c.axes()[2], axes[2]) < -0.999999);
        c.orbit(0., PI, 0.);
        for (a, b) in c.axes().into_iter().zip(axes) {
            assert!(dot(a, b) > 0.999999);
        }
        for _ in 0..12 {
            c.orbit(PI / 6., 0., 0.);
        }
        assert!(dot(c.axes()[2], axes[2]) > 0.999999);
        c.snap();
        for a in c.axes() {
            assert!(a.iter().any(|n| n.abs() > 0.999999));
        }
    }

    #[test]
    fn transfer_and_zoom_keep_offset_center_and_scale() {
        let ctx = egui::Context::default();
        ctx.run_ui(Default::default(), |ui| {
            for perspective in [false, true] {
                let mut c = Camera {
                    perspective,
                    ..Default::default()
                };
                let mut nav = Navigation::default();
                for scale in [5., 10.] {
                    let center = Vec2::new(17., 22.);
                    nav.transfer = Some(super::super::super::Camera {
                        center,
                        scale,
                        vertical: -1.,
                    });
                    nav.prepare(&mut c, BOARD, SIZE, 0.5, &[]);
                    let f = Frame::draw(ui, SIZE, c, BOARD, &[]);
                    let f = Frame { ratio: 0.5, ..f };
                    let (view, lost) = f.planar();
                    assert!(!lost);
                    assert!(
                        (view.center - center).length() < 1e-4 && (view.scale - scale).abs() < 1e-4
                    );
                    f.pan_step(&mut c, Vec2::X, 12.7);
                    assert!((c.pan.x - f.camera.pan.x - 12.7 * scale * 0.5).abs() < 1e-4);
                    let point = [21., 25., 1.];
                    let p = Transform::new(c, BOARD, SIZE).project(point);
                    c.zoom_at(Vec2::new(p[0] as f32 - 100., p[1] as f32 - 75.), 1.5);
                    let q = Transform::new(c, BOARD, SIZE).project(point);
                    assert!(sub(q, p).iter().all(|v| v.abs() < 1e-4));
                }
                c.tilt = FRAC_PI_2;
                let (view, lost) = Frame::draw(ui, SIZE, c, BOARD, &[]).planar();
                assert!(lost);
                assert_eq!(view.center, Vec2::new(25., 20.));
            }
        })
        .textures_delta
        .clear();
    }
    #[test]
    fn visible_overhang_fits_and_software_hits_match_projected_triangles() {
        let ctx = egui::Context::default();
        ctx.run_ui(Default::default(), |ui| {
            let id = Id::new_v4();
            let surfaces = [Surface {
                color: None,
                occurrence: 0,
                opacity: 1.,
                layer: Layer::Body,
                owner: Some(id),
                triangles: vec![[[60., 0., 2.], [85., 0., 2.], [60., 30., 2.]]],
            }];
            for perspective in [false, true] {
                let mut c = Camera {
                    perspective,
                    yaw: 0.,
                    tilt: 0.,
                    ..Default::default()
                };
                for visible in [true, false] {
                    c.show[Layer::Body as usize] = visible;
                    let mut nav = Navigation {
                        fit: true,
                        ..Default::default()
                    };
                    nav.prepare(&mut c, BOARD, SIZE, 1., &surfaces);
                    let f = Frame::draw(ui, SIZE, c, BOARD, &surfaces);
                    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(200., 150.));
                    let p = f.project(rect, [65., 10., 2.]);
                    assert_eq!(
                        f.pick(rect, p, &surfaces).and_then(|(_, v)| v),
                        visible.then_some(id)
                    );
                    assert_eq!(f.triangle(rect, p, &surfaces), visible.then_some((0, 0)));
                    if visible {
                        assert!(rect.contains(f.project(rect, [85., 0., 2.])));
                    }
                }
            }
        })
        .textures_delta
        .clear();
    }

    #[test]
    fn shift_captures_before_axis_choice_and_release_stops_motion() {
        use egui::{Event, Modifiers, PointerButton};
        let ctx = egui::Context::default();
        let mut nav = Navigation::default();
        let mut c = Camera {
            yaw: 0.,
            tilt: 0.,
            perspective: true,
            ..Default::default()
        };
        let at = Pos2::new(88., 68.);
        let arrow = at + Vec2::X * 30.;
        let end = arrow + Vec2::new(23., 15.);
        let mut run = |mut events: Vec<Event>, shift| {
            events.insert(
                0,
                Event::ModifiersChanged(Modifiers {
                    shift,
                    ..Default::default()
                }),
            );
            ctx.run_ui(
                egui::RawInput {
                    events,

                    ..Default::default()
                },
                |ui| {
                    let (_, r) =
                        ui.allocate_exact_size(Vec2::new(200., 150.), Sense::click_and_drag());
                    nav.input(ui, &r, &mut c, BOARD, SIZE, 1.);
                },
            )
            .textures_delta
            .clear();
            (c, nav.sphere, nav.handle)
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::SHIFT,
        };
        run(vec![Event::PointerMoved(at)], false);
        let (initial, sphere, _) = run(vec![], true);
        let (center, pivot) = sphere.unwrap();
        assert_eq!(center, at);
        run(vec![Event::PointerMoved(arrow)], true);
        run(vec![button(arrow, true)], true);
        let (after, _, handle) = run(vec![Event::PointerMoved(end)], true);
        assert_eq!(handle, Some(Handle::Horizontal));
        assert!(after != initial);
        assert!(dot(after.axes()[1], initial.axes()[1]) > 0.99999);
        let project = |camera| Transform::new(camera, BOARD, SIZE).project(pivot);
        assert!(
            sub(project(after), project(initial))[..2]
                .iter()
                .all(|d| d.abs() < 1e-5)
        );
        run(vec![button(end, false)], true);
        let (released, sphere, _) = run(vec![Event::PointerMoved(at)], false);
        assert!(released == after && sphere.is_none());
    }

    #[test]
    fn batched_secondary_drags_use_only_press_through_release() {
        use egui::{Event, Modifiers, PointerButton};
        let run = |mods: Modifiers, batch: bool| {
            let ctx = egui::Context::default();
            let mut nav = Navigation::default();
            let mut c = Camera {
                yaw: 0.,
                tilt: 0.,
                ..Default::default()
            };
            let at = Pos2::new(88., 68.);
            let press = at + Vec2::X * 30.;
            let end = press + Vec2::new(15., -20.);
            let mut frame = |events| {
                ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        let (_, r) =
                            ui.allocate_exact_size(Vec2::new(200., 150.), Sense::click_and_drag());
                        nav.input(ui, &r, &mut c, BOARD, SIZE, 1.);
                    },
                )
                .textures_delta
                .clear();
            };
            frame(vec![Event::PointerMoved(at)]);
            frame(vec![Event::ModifiersChanged(mods)]);
            let button = |pos, pressed| Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Secondary,
                modifiers: mods,
            };
            let events = vec![
                Event::PointerMoved(press),
                button(press, true),
                Event::PointerMoved(end),
                button(end, false),
                Event::PointerMoved(at),
            ];
            if batch {
                frame(events);
            } else {
                for e in events {
                    frame(vec![e]);
                }
            }
            c
        };
        for mods in [Modifiers::SHIFT, Modifiers::NONE, Modifiers::CTRL] {
            let c = run(mods, true);
            assert!(c == run(mods, false));
            if mods.shift {
                assert!((c.tilt.to_degrees() - 7.5).abs() < 1e-5);
            } else if mods.ctrl {
                assert!((c.zoom - 1.14).abs() < 1e-5);
            } else {
                assert_eq!(c.pan, Vec2::new(15., -20.));
            }
        }
    }
}
