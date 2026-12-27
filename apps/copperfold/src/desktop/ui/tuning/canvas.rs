use super::*;
use egui::{Key, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grip {
    Body,
    Side(i32),
    End(i32),
    Corner(i32, i32),
}
pub(super) struct Drag {
    origin: Pos2,
    zone: Grip,
    original: Profile,
    snap: bool,
}
struct Sleeve {
    origin: Pos2,
    u: Vec2,
    v: Vec2,
    min: Vec2,
    max: Vec2,
}
impl Sleeve {
    fn get(g: &Pattern, view: &View) -> Option<Self> {
        let l = g.lanes.first()?;
        if !g.editable() {
            return None;
        }
        let [a, b] = l.leg().map(|p| view.screen(p));
        let u = (b - a).normalized();
        let v = Vec2::new(-u.y, u.x) * view.camera.vertical;
        let mut min = Vec2::splat(f32::INFINITY);
        let mut max = Vec2::splat(f32::NEG_INFINITY);
        let mut include = |p: Point| {
            let r = view.screen(p) - a;
            let q = Vec2::new(r.dot(u), r.dot(v));
            min = min.min(q);
            max = max.max(q);
        };
        for lane in &g.lanes {
            for t in &lane.tracks {
                if lane.original.is_empty() && t.vertices.len() > lane.baseline.len() {
                    for &p in &t.vertices
                        [lane.segment + 1..=lane.segment + t.vertices.len() - lane.baseline.len()]
                    {
                        include(p);
                    }
                } else {
                    for &p in &t.vertices {
                        include(p);
                    }
                }
            }
            for arc in &lane.arcs {
                for p in arc.path() {
                    include(p);
                }
            }
        }
        let pad =
            Vec2::splat((l.width as f32 * view.camera.scale / NATIVE_PER_MM / 2. + 5.).max(7.));
        Some(Self {
            origin: a,
            u,
            v,
            min: min - pad,
            max: max + pad,
        })
    }
    fn at(&self, x: i32, y: i32) -> Pos2 {
        let mid = (self.min + self.max) * 0.5;
        let r = (self.max - self.min) * 0.5;
        self.origin + self.u * (mid.x + x as f32 * r.x) + self.v * (mid.y + y as f32 * r.y)
    }
    fn hit(&self, q: Pos2) -> Option<Grip> {
        let delta = q - self.origin;
        let p = Vec2::new(self.u.dot(delta), self.v.dot(delta));
        let bound = |a: f32, b: f32, t: f32| {
            if (t - a).abs() < 7. {
                -1
            } else if (t - b).abs() < 7. {
                1
            } else {
                0
            }
        };
        if p.x < self.min.x - 7.
            || p.x > self.max.x + 7.
            || p.y < self.min.y - 7.
            || p.y > self.max.y + 7.
        {
            return None;
        }
        Some(
            match (
                bound(self.min.x, self.max.x, p.x),
                bound(self.min.y, self.max.y, p.y),
            ) {
                (0, 0) => Grip::Body,
                (0, y) => Grip::Side(y),
                (x, 0) => Grip::End(x),
                (x, y) => Grip::Corner(x, y),
            },
        )
    }
    fn draw(&self, p: &egui::Painter) {
        let corners = [(-1, -1), (1, -1), (1, 1), (-1, 1), (-1, -1)].map(|(x, y)| self.at(x, y));
        p.extend(egui::Shape::dashed_line(
            &corners,
            Stroke::new(1., Color32::WHITE),
            4.,
            3.,
        ));
        for &c in &corners[..4] {
            p.rect_filled(
                Rect::from_center_size(c, Vec2::splat(8.)),
                0.,
                Color32::WHITE,
            );
        }
        for (x, y) in [(-1, 0), (1, 0), (0, 1), (0, -1)] {
            p.circle_filled(self.at(x, y), 4., Color32::WHITE);
        }
    }
    fn motion(&self, d: &Drag, at: Pos2, m: Modifiers, scale: f32) -> Profile {
        let mut p = d.original.clone();
        if !p.valid() {
            return p;
        }
        let delta = (at - d.origin) * (1000. / scale);
        let (dx, dy) = (
            delta.dot(self.u).round().clamp(-1e6, 1e6) as i32,
            delta.dot(self.v).round().clamp(-1e6, 1e6) as i32,
        );
        if m.ctrl && p.shape == Shape::Accordion && d.zone != Grip::Body {
            p.pivot = match d.zone {
                Grip::End(x) | Grip::Corner(x, _) => -x,
                _ => 0,
            };
            let pivot = self.at(p.pivot, 0);
            let a = d.origin - pivot;
            let b = at - pivot;
            let degrees = (a.dot(self.u) * b.dot(self.v) - a.dot(self.v) * b.dot(self.u))
                .atan2(a.dot(b))
                .to_degrees();
            let step = if d.snap { 45. } else { 1. };
            p.rotation_deg = (p.rotation_deg + (degrees / step).round() as i32 * step as i32) % 360;
        } else if m.shift && !matches!(d.zone, Grip::End(_)) {
            p.offset_um += dx;
        } else if m.ctrl && !matches!(d.zone, Grip::Side(_)) {
            p.shift_um += dy;
        } else {
            if d.zone == Grip::Body {
                p.offset_um += dx;
                p.shift_um += dy;
            }
            if let Grip::Side(y) | Grip::Corner(_, y) = d.zone {
                if p.shape == Shape::Trombone {
                    let intervals =
                        (2 * p.lobes) as i32 * if p.style == Style::Rounded { 2 } else { 1 };
                    p.flat_um = p.flat_um.saturating_add_signed(y * dy / intervals);
                } else {
                    p.height_um = p.height_um.saturating_add_signed(y * dy);
                }
                p.goal = Goal::Height;
            }
            if let Grip::End(x) | Grip::Corner(x, _) = d.zone {
                if p.shape == Shape::Trombone {
                    p.height_um = p.height_um.saturating_add_signed(x * dx);
                    p.goal = Goal::Height;
                    p.offset_um += dx / 2;
                    return p;
                }
                let spacing = if p.shape == Shape::Sawtooth {
                    &mut p.tooth_width_um
                } else {
                    &mut p.flat_um
                };
                *spacing = spacing.saturating_add_signed(x * dx / (2 * p.lobes - 1) as i32);
                p.offset_um += dx / 2;
            }
        }
        p
    }
}
fn draw(p: &egui::Painter, v: &View, g: &Pattern, preview: bool) {
    for lane in &g.lanes {
        for t in &lane.tracks {
            p.add(egui::Shape::line(
                t.vertices.iter().map(|&a| v.screen(a)).collect(),
                Stroke::new(
                    (t.width as f32 * v.camera.scale / NATIVE_PER_MM).max(2.),
                    if preview {
                        Color32::from_rgb(255, 88, 68)
                    } else {
                        Color32::from_rgb(226, 52, 45)
                    },
                ),
            ));
        }
        for arc in &lane.arcs {
            p.add(egui::Shape::line(
                arc.path().iter().map(|&a| v.screen(a)).collect(),
                Stroke::new(2., Color32::RED),
            ));
        }
        if lane.baseline.len() > 1 {
            p.add(egui::Shape::line(
                lane.baseline.iter().map(|&a| v.screen(a)).collect(),
                Stroke::new(1.4, Color32::LIGHT_GREEN),
            ));
        }
    }
    if let Some(sleeve) = Sleeve::get(g, v) {
        sleeve.draw(p);
    }
}
fn banner(p: &egui::Painter, r: Rect, text: &str, color: Color32) {
    let galley = p.layout(
        text.into(),
        egui::FontId::proportional(13.),
        color,
        (r.width() - 28.).max(80.),
    );
    let origin = r.left_bottom() + Vec2::new(12., -galley.size().y - 14.);
    p.rect_filled(
        Rect::from_min_size(origin, galley.size()).expand(5.),
        3.,
        Color32::from_black_alpha(222),
    );
    p.galley(origin, galley, color);
}
fn gauge(
    p: &egui::Painter,
    v: &View,
    s: &ProjectState,
    next: &ProjectState,
    g: &Pattern,
    canvas: Rect,
    anchor: Option<Pos2>,
) -> Rect {
    let net = g.lanes[0].net_id;
    let Ok(actual) = measured_mm(next, net) else {
        return Rect::NOTHING;
    };
    let preview = !std::ptr::eq(s, next);
    let phase = if preview { "Projected" } else { "Measured" };
    let profile = &g.profile;
    let target = match profile.goal {
        Goal::Manual | Goal::FromRules => profile.target_um as f64 / 1000.,
        Goal::FromNet => profile
            .reference
            .and_then(|i| signals::pattern::reference_mm(next, i, g.lanes.len() == 2).ok())
            .unwrap_or(0.),
        Goal::Increment => {
            let lane = &g.lanes[0];
            let baseline = lane
                .baseline
                .windows(2)
                .map(|w| {
                    (w[0].x.abs_diff(w[1].x) as f64).hypot(w[0].y.abs_diff(w[1].y) as f64)
                        * 0.00000254
                })
                .sum::<f64>();
            actual - lane.length_mm() + baseline + profile.target_um as f64 / 1000.
        }
        _ => actual,
    };
    if target <= 0. && profile.goal == Goal::FromNet {
        banner(
            p,
            canvas,
            "Reference unavailable · choose another routed net",
            Color32::YELLOW,
        );
        return Rect::NOTHING;
    }
    let width = (canvas.width() - 30.).clamp(80., 330.);
    let center =
        anchor.unwrap_or_else(|| Sleeve::get(g, v).map_or(canvas.center(), |sl| sl.at(0, 0)));
    let x = (center.x - width * 0.5).clamp(
        canvas.left() + 12.,
        (canvas.right() - width - 12.).max(canvas.left() + 12.),
    );
    let y = if anchor.is_none() || center.y > canvas.center().y {
        canvas.top() + 26.
    } else {
        canvas.bottom() - 35.
    };
    let at = Pos2::new(x, y);
    let box_rect = Rect::from_min_size(at, Vec2::new(width, 9.));
    p.rect_filled(
        box_rect.expand2(Vec2::new(5., 17.)),
        3.,
        Color32::from_black_alpha(205),
    );
    p.rect_filled(box_rect, 2., Color32::DARK_GRAY);
    let mut min = 0_f64;
    let mut max = f64::INFINITY;
    for row in signals::pattern::rule_rows(next, g.lanes[0].members[0], g.lanes.len() == 2) {
        if let Some(a) = row.bounds_mm[0] {
            min = min.max(a);
        }
        if let Some(a) = row.bounds_mm[1] {
            max = max.min(a);
        }
    }
    let peak = if max.is_finite() {
        target.max(max)
    } else {
        target
    };
    let scale = width * 0.91 / peak.max(actual).max(min).max(0.001) as f32;
    p.rect_filled(
        Rect::from_min_size(at, Vec2::new(actual as f32 * scale, 9.)),
        1.,
        Color32::from_rgb(61, 186, 92),
    );
    for (value, color) in [(min, Color32::LIGHT_BLUE), (max, Color32::LIGHT_RED)] {
        if value > 0. && value.is_finite() {
            let x = at + Vec2::X * (value as f32 * scale);
            p.line_segment(
                [x - Vec2::Y * 5., x + Vec2::Y * 14.],
                Stroke::new(2., color),
            );
        }
    }
    let marker = at + Vec2::new(target as f32 * scale, 0.);
    p.line_segment(
        [marker - Vec2::Y * 3., marker + Vec2::Y * 12.],
        Stroke::new(2., Color32::WHITE),
    );
    let delta = target - actual;
    let label = if profile.goal == Goal::Height {
        format!("{phase} {actual:.6} mm")
    } else {
        format!("{phase} {actual:.6} mm   Target {target:.6} mm")
    };
    p.text(
        at - Vec2::Y * 2.,
        egui::Align2::LEFT_BOTTOM,
        label,
        egui::FontId::proportional(12.),
        Color32::WHITE,
    );
    let mut line = if profile.goal == Goal::FromRules && s.pcb.pattern(g.id).is_some() {
        "Last rule target · recheck DRC".into()
    } else if profile.goal == Goal::Height {
        "Manual height".into()
    } else if delta.abs() <= 0.00001 {
        format!("Grid Δ {:+.6} mm", -delta)
    } else {
        format!(
            "{} {:.6} mm",
            if delta < -0.00001 {
                "Overrun"
            } else {
                "Remaining"
            },
            delta.abs()
        )
    };
    if let Some(pair) = next
        .pcb
        .board
        .signals
        .pairs
        .iter()
        .find(|a| a.nets().contains(&net))
        && let (Some(a), Some(b)) = (net_mm(next, pair.positive), net_mm(next, pair.negative))
    {
        line += &format!("   Skew {:.5} mm", (a - b).abs());
    }
    p.text(
        at + Vec2::Y * 10.,
        egui::Align2::LEFT_TOP,
        line,
        egui::FontId::proportional(11.),
        Color32::LIGHT_GREEN,
    );
    box_rect.expand2(Vec2::new(5., 17.))
}
fn adjust(p: &mut Profile, key: impl Fn(Key) -> bool, shift: bool) {
    if key(Key::Space) && p.shape != Shape::Sawtooth {
        p.style = [Style::MiteredLines, Style::MiteredArcs, Style::Rounded]
            [(p.style as usize + if shift { 2 } else { 1 }) % 3];
    }
    let bump = |v: &mut u32, step: u32, minus, plus, max| {
        if key(minus) {
            *v = v.saturating_sub(step).max(u32::from(max != 100));
        }
        if key(plus) {
            *v = v.saturating_add(step).min(max);
        }
    };
    if p.shape != Shape::Sawtooth {
        bump(
            &mut p.flat_um,
            p.space_step,
            Key::Num3,
            Key::Num4,
            1_000_000,
        );
        if p.style != Style::Rounded {
            bump(&mut p.miter, p.miter_step, Key::Num1, Key::Num2, 100);
        }
    }
    if p.shape != Shape::Trombone && (key(Key::Comma) || key(Key::Period)) {
        p.goal = Goal::Height;
        bump(
            &mut p.height_um,
            p.height_step,
            Key::Comma,
            Key::Period,
            1_000_000,
        );
    }
    if key(Key::S) && p.shape != Shape::Accordion {
        p.single_side = !p.single_side;
        if !p.single_side {
            p.shift_um = 0;
        }
    }
}
// Guided routing also starts on Ctrl-drag. Resolve ownership at the original
// press, even if the pointer has already left a narrow grip at drag threshold.
fn tuning_priority(
    active: bool,
    mods: Modifiers,
    origin: Option<Pos2>,
    sleeve: impl FnOnce() -> Option<Sleeve>,
) -> bool {
    active || mods.ctrl && origin.is_some_and(|pos| sleeve().is_some_and(|s| s.hit(pos).is_some()))
}
impl DesktopApp {
    pub(in super::super) fn tuning_has_pickup(
        &self,
        ui: &egui::Ui,
        s: &ProjectState,
        v: &View,
    ) -> bool {
        let (mods, origin) = ui.input(|i| (i.modifiers, i.pointer.press_origin()));
        tuning_priority(self.tuning.active(), mods, origin, || {
            if self.tool != Tool::Select {
                return None;
            }
            let ids = self.selected_patterns(s)?;
            let [id] = ids.as_slice() else {
                return None;
            };
            Sleeve::get(s.pcb.pattern(*id)?, v)
        })
    }
    pub(in super::super) fn pattern_canvas(
        &mut self,
        ui: &mut egui::Ui,
        r: &egui::Response,
        p: &egui::Painter,
        s: &ProjectState,
        v: &View,
    ) -> bool {
        self.sync_pattern();
        let Some(mut e) = self.tuning.edit.take() else {
            return false;
        };
        let canvas = self.feedback_canvas(ui, r.rect).intersect(p.clip_rect());
        let overlay = p
            .ctx()
            .layer_painter(egui::LayerId::new(
                egui::Order::Middle,
                r.id.with("tuning-overlay"),
            ))
            .with_clip_rect(p.clip_rect());
        let p = &overlay;
        let ctx = ui.ctx().clone();
        let key = |k| ctx.input(|i| i.key_pressed(k)) && !ctx.text_edit_focused();
        let mods = ui.input(|i| i.modifiers);
        let selected = e.ids.first().and_then(|&id| s.pcb.pattern(id));
        if e.ids.len() > 1 {
            for &id in &e.ids {
                if let Some(g) = s.pcb.pattern(id) {
                    draw(p, v, g, false);
                }
            }
            self.tuning.edit = Some(e);
            return false;
        }
        if let Some(g) = selected {
            if e.drag.is_none() && mods.shift && key(Key::G) {
                self.tuning.hide_gauge ^= true;
            }
            if e.drag.is_none()
                && r.drag_started_by(egui::PointerButton::Primary)
                && let Some(origin) = ui.input(|i| i.pointer.press_origin())
                && let Some(zone) = Sleeve::get(g, v).and_then(|sl| sl.hit(origin))
            {
                e.drag = Some(Drag {
                    origin,
                    zone,
                    original: e.profile.clone(),
                    snap: true,
                });
            }
            if e.drag.is_none() && e.profile == g.profile && e.layer == g.layer {
                draw(p, v, g, false);
                let gauge_rect = if !self.tuning.hide_gauge {
                    gauge(p, v, s, s, g, canvas, r.hover_pos())
                } else {
                    Rect::NOTHING
                };
                if let Some(pos) = r.hover_pos()
                    && !self.free.docks.covers(pos)
                    && let Some(sleeve) = Sleeve::get(g, v)
                    && let Some(grip) = sleeve.hit(pos)
                {
                    let hint = match (grip, g.profile.shape) {
                        (Grip::Body, _) => "Drag to move tuning pattern",
                        (_, Shape::Accordion) => "Drag to resize · Ctrl pivot · R snap",
                        (Grip::Side(_), _) => "Drag to resize · Shift slide",
                        _ => "Drag to resize · Ctrl move across",
                    };
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
                    let mut avoid = vec![gauge_rect];
                    for x in -1..=1 {
                        for y in -1..=1 {
                            if x != 0 || y != 0 {
                                avoid.push(Rect::from_center_size(
                                    sleeve.at(x, y),
                                    Vec2::splat(12.),
                                ));
                            }
                        }
                    }
                    canvas_feedback(p, canvas, pos, hint, &avoid);
                }

                self.tuning.edit = Some(e);
                return false;
            }
        }
        draw_pcb_components(p, s, v, &self.selection, self.pcb_options());
        if e.paused {
            if e.tune.as_ref().is_some_and(|t| !t.track.is_nil()) {
                match e.preview(s) {
                    Ok(next) => {
                        if let Some(g) = next.pcb.board.patterns.last() {
                            draw(p, v, g, true);
                            if !self.tuning.hide_gauge {
                                gauge(p, v, s, next, g, canvas, None);
                            }
                        }
                    }
                    Err(msg) => banner(p, canvas, msg, Color32::YELLOW),
                }
            }
            let button = Rect::from_center_size(canvas.center(), Vec2::new(116., 32.));
            // Keep the control on the same layer as the preview copper.
            let resume = ui.interact(button, r.id.with("resume"), Sense::click());
            let visual = ui.style().interact(&resume);
            p.rect_filled(button, 3., visual.bg_fill);
            p.rect_stroke(button, 3., visual.bg_stroke, egui::StrokeKind::Inside);
            p.text(
                button.center(),
                egui::Align2::CENTER_CENTER,
                "Resume",
                egui::FontId::proportional(13.),
                visual.fg_stroke.color,
            );
            if resume.clicked() || key(Key::Escape) || key(Key::Tab) {
                e.paused = false;
                ui.memory_mut(|m| m.stop_text_input());
            }
            self.tuning.edit = Some(e);
            return true;
        }
        if r.secondary_clicked() || key(Key::Escape) {
            if let Some(t) = &mut e.tune
                && !t.track.is_nil()
            {
                t.track = Id::nil();
                e.pickup = None;
                e.sweep = None;
                e.profile.offset_um = 0;
                e.trial = None;
                self.tuning.edit = Some(e);
                self.status = "Preview dropped · pick another run or Esc to exit".into();
            } else {
                self.tuning.cancel();
                self.status = "Tuning cancelled".into();
            }
            return true;
        }
        if key(Key::Tab) && e.tune.is_some() {
            e.paused = true;
            self.reveal(PanelTab::Properties);
            self.tuning.edit = Some(e);
            return true;
        }
        if (selected.is_none() || e.drag.is_some()) && mods.shift && key(Key::G) {
            self.tuning.hide_gauge ^= true;
        }
        if mods.shift && key(Key::F1) {
            self.tuning.help ^= true;
        }
        let pos = r.hover_pos().or_else(|| r.interact_pointer_pos());
        if let Some(d) = &mut e.drag
            && let Some(g) = selected
            && let Some(sl) = Sleeve::get(g, v)
            && let Some(at) = pos
        {
            if key(Key::R) {
                d.snap ^= true;
            }
            adjust(&mut d.original, key, mods.shift);
            e.profile = sl.motion(d, at, mods, v.camera.scale);
            if mods.shift && !matches!(d.zone, Grip::End(_)) && e.profile.shape != Shape::Accordion
            {
                let lane = &g.lanes[0];
                let closest = lane
                    .baseline
                    .windows(2)
                    .enumerate()
                    .map(|(i, w)| {
                        let [a, b] = [v.screen(w[0]), v.screen(w[1])];
                        (primitive::segment_distance([a, b], at), i, a, b)
                    })
                    .min_by(|x, y| x.0.total_cmp(&y.0));
                if let Some((gap, i, a, b)) = closest
                    && i != lane.segment
                    && gap < 20.
                {
                    e.profile.run = Some(i);
                    e.profile.offset_um =
                        (((at - a).dot((b - a).normalized()) - (b - a).length() / 2.) * 1000.
                            / v.camera.scale)
                            .round() as i32;
                }
            }
        } else {
            adjust(&mut e.profile, key, mods.shift);
        }
        let mut ready = true;
        if let Some(t) = &mut e.tune {
            if t.track.is_nil() {
                ready = false;
                if let Some(pos) = pos
                    && self.pcb_ui.filter.tracks
                    && self.pick_layer(self.layer)
                {
                    let mut best = 10.;
                    let mut hit = None;
                    for a in s
                        .pcb
                        .tracks
                        .iter()
                        .filter(|a| a.layer == self.layer && self.allows(a.id))
                    {
                        for (j, w) in a.vertices.windows(2).enumerate() {
                            let ends = [v.screen(w[0]), v.screen(w[1])];
                            let d = primitive::segment_distance(ends, pos);
                            if d < best {
                                best = d;
                                hit = Some((ends, a.id, j));
                            }
                        }
                    }
                    if let Some((ends, id, j)) = hit {
                        p.line_segment(ends, Stroke::new(4., Color32::LIGHT_GREEN));
                        if r.clicked() {
                            t.track = id;
                            t.segment = j;
                            e.pickup = Some(v.native(pos, 0.));
                            ui.ctx().request_repaint();
                        }
                    }
                }
            } else if let Some(pos) = pos
                && let Some(w) = s
                    .pcb
                    .tracks
                    .iter()
                    .find(|a| a.id == t.track)
                    .and_then(|a| a.vertices.windows(2).nth(t.segment))
            {
                let a = v.screen(w[0]);
                let b = v.screen(w[1]);
                p.line_segment([a, b], Stroke::new(2., Color32::DARK_GREEN));
                let slide = mods.shift && e.profile.shape != Shape::Accordion;
                if !slide && let Some(anchor) = e.pickup {
                    let distance = (pos - v.screen(anchor)).dot((b - a).normalized()).abs() * 1000.
                        / v.camera.scale;
                    let pitch = if e.profile.shape == Shape::Sawtooth {
                        e.profile.tooth_width_um
                    } else {
                        e.profile.flat_um
                    };
                    e.sweep =
                        Some((distance / pitch.max(1) as f32).floor().clamp(0., 63.) as u32 + 1);
                }
                e.profile.offset_um =
                    (((pos - a).dot((b - a).normalized()) - (b - a).length() / 2.) * 1000.
                        / v.camera.scale)
                        .round() as i32;
            }
        }
        let mut text = if ready {
            "Click to commit · Tab Properties · Esc cancel".to_string()
        } else {
            "Pick a routed trace · Tab Properties · Esc exit".into()
        };
        let mut color = Color32::LIGHT_GREEN;
        let mut commit = false;
        let dragging = e.drag.is_some();
        let released = dragging && r.drag_stopped_by(egui::PointerButton::Primary);
        let placing = e.tune.is_some();
        if ready {
            if dragging {
                text = "Drag to resize · Shift slide · Ctrl pivot / across · R snap · Esc cancel"
                    .into();
            }
            match e.preview(s) {
                Ok(next) => {
                    if let Some(g) = next.pcb.board.patterns.last() {
                        draw(p, v, g, true);
                        text.push_str(&format!(
                            " · {} repeats · {} {} µm",
                            g.profile.lobes,
                            if g.profile.shape == Shape::Trombone {
                                "return"
                            } else {
                                "height"
                            },
                            g.profile.height_um
                        ));
                        if !self.tuning.hide_gauge {
                            gauge(p, v, s, next, g, canvas, None);
                        }
                        if matches!(g.profile.goal, Goal::Height | Goal::Increment) {
                            text.push_str(" · Review skew");
                        }
                    }
                    commit = released || placing && r.clicked();
                }
                Err(msg) => {
                    color = Color32::YELLOW;
                    text = format!("{msg} · Adjust controls or Esc");
                    if let Some(g) = selected {
                        draw(p, v, g, false);
                    } else if let Some(t) = e.tune.as_ref()
                        && let Some(host) = s.pcb.tracks.iter().find(|a| a.id == t.track)
                        && let Some(w) = host.vertices.windows(2).nth(t.segment)
                    {
                        let [a, b] = [v.screen(w[0]), v.screen(w[1])];
                        let u = (b - a).normalized();
                        let normal = Vec2::new(-u.y, u.x) * v.camera.vertical;
                        let center = a
                            + (b - a) * 0.5
                            + u * e.profile.offset_um as f32 * v.camera.scale / 1000.;
                        let half = u * ((b - a).length() * 0.25);
                        let high = normal
                            * (e.profile.height_um as f32 * v.camera.scale / 1000.)
                                .clamp(7., 1000.)
                            * if e.profile.reverse { -1. } else { 1. };
                        p.extend(egui::Shape::dashed_line(
                            &[
                                center - half,
                                center - half + high,
                                center + half + high,
                                center + half,
                                center - half,
                            ],
                            Stroke::new(1., Color32::WHITE),
                            4.,
                            3.,
                        ));
                    }
                }
            }
        }
        if self.tuning.help {
            text += "\nSpace / Shift+Space corners · 1/2 miter · 3/4 space · ,/. height · S single side · Shift+G gauge · Shift+F1 close help";
        }
        banner(p, canvas, &text, color);
        if commit && self.commit_pattern(&mut e) && !placing {
            return true;
        }
        if released {
            if !commit {
                self.status = text;
            }
            return true;
        }
        self.tuning.edit = Some(e);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sleeve() -> Sleeve {
        Sleeve {
            origin: Pos2::ZERO,
            u: Vec2::X,
            v: Vec2::Y,
            min: Vec2::new(20., 20.),
            max: Vec2::new(220., 80.),
        }
    }
    #[test]
    fn resize_slide_and_pivot_use_initial_pickup() {
        let s = sleeve();
        let grip = |x, y| s.hit(s.at(x, y)).unwrap();
        assert_eq!(grip(0, 0), Grip::Body);
        assert_eq!(grip(-1, 1), Grip::Corner(-1, 1));
        assert_eq!(grip(-1, 0), Grip::End(-1));
        assert_eq!(grip(0, 1), Grip::Side(1));
        let mut drag = Drag {
            origin: s.at(0, 1),
            zone: grip(0, 1),
            snap: true,
            original: Profile {
                shape: Shape::Sawtooth,
                ..Default::default()
            },
        };
        let pos = drag.origin + Vec2::new(15., 10.);
        let slide = s.motion(&drag, pos, Modifiers::SHIFT, 100.);
        let resize = s.motion(&drag, pos, Modifiers::NONE, 100.);
        assert_eq!(slide.offset_um, 150);
        assert_eq!(resize.offset_um, 0);
        assert_eq!(resize.height_um, slide.height_um + 100);
        drag.origin = s.at(-1, 0);
        drag.zone = grip(-1, 0);
        let pos = drag.origin + Vec2::new(100., 90.);
        assert_eq!(s.motion(&drag, pos, Modifiers::CTRL, 100.).shift_um, 900);
        drag.original.shape = Shape::Accordion;
        let snapped = s.motion(&drag, pos, Modifiers::CTRL, 100.);
        assert_eq!((snapped.rotation_deg, snapped.pivot), (-45, 1));
        drag.snap = false;
        assert_eq!(
            s.motion(&drag, pos, Modifiers::CTRL, 100.).rotation_deg,
            -42
        );
    }
    #[test]
    fn ctrl_before_drag_threshold_routes_to_sleeve_only_at_pickup() {
        let ctrl = Modifiers::CTRL;
        let selected = || Some(sleeve());
        for zone in [(-1, 0), (0, 0), (0, 1)] {
            let start = Some(sleeve().at(zone.0, zone.1));
            assert!(tuning_priority(false, ctrl, start, selected));
            assert!(!tuning_priority(false, ctrl, start, || None));
            assert!(!tuning_priority(false, Modifiers::ALT, start, selected));
        }
        let outside = Some(Pos2::new(400., 200.));
        assert!(!tuning_priority(false, ctrl, outside, selected));
        assert!(tuning_priority(true, ctrl, outside, || None));
    }
    #[test]
    fn live_shortcuts_preserve_independent_steps() {
        let mut p = Profile {
            shape: Shape::Trombone,
            shift_um: 100,
            space_step: 37,
            height_step: 61,
            miter_step: 9,
            ..Default::default()
        };
        adjust(
            &mut p,
            |k| matches!(k, Key::S | Key::Num3 | Key::Num1 | Key::Period),
            false,
        );
        assert_eq!(
            (p.shift_um, p.flat_um, p.miter, p.height_um),
            (0, 1463, 91, 1207)
        );
        p.miter = 1;
        adjust(&mut p, |k| k == Key::Num1, false);
        assert_eq!(p.miter, 0);
        adjust(&mut p, |k| k == Key::Space, true);
        assert_eq!(p.style, Style::Rounded);
        adjust(&mut p, |k| k == Key::Space, false);
        assert_eq!(p.style, Style::MiteredLines);
        p.shape = Shape::Sawtooth;
        adjust(&mut p, |k| matches!(k, Key::Space | Key::Period), false);
        assert_eq!(
            (p.height_um, p.goal, p.style),
            (1268, Goal::Height, Style::MiteredLines)
        );
    }
}

#[test]
fn tuning_hint_avoids_grip_and_gauge_at_each_visible_edge() {
    for width in [160., 320., 600.] {
        let canvas = Rect::from_min_size(Pos2::new(210., 135.), Vec2::new(width, 280.));
        for x in [canvas.left(), canvas.center().x, canvas.right()] {
            for y in [canvas.top(), canvas.center().y, canvas.bottom()] {
                let at = Pos2::new(x, y);
                let gauge = Rect::from_center_size(
                    Pos2::new(
                        canvas.center().x,
                        if y > canvas.center().y {
                            canvas.top() + 30.
                        } else {
                            canvas.bottom() - 30.
                        },
                    ),
                    Vec2::new(width - 10., 43.),
                );
                let hint = feedback_rect(canvas, at, Vec2::new(width.min(240.), 50.), &[gauge]);
                assert!(canvas.contains_rect(hint));
                assert!(!hint.expand(9.).contains(at));
                assert!(!hint.intersects(gauge));
            }
        }
    }
}

#[test]
fn selected_pattern_shift_g_reaches_gauge_and_plain_g_opens_grid() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("tuning.edaproj");
    let mut s = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    eda_format::project_io::save_all(&path, &s).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    app.select_tab(Tab::Pcb);
    let t = &s.pcb.tracks[0];
    let id = t.id;
    s.pcb.board.patterns.push(Pattern {
        id: Id::new_v4(),
        source: None,
        layer: t.layer,
        profile: Profile {
            shape: Shape::Trombone,
            ..Default::default()
        },
        lanes: vec![eda_model::tuning::Lane {
            net_id: t.net_id,
            segment: 0,
            width: t.width,
            width_nm: None,
            baseline: t.vertices.clone(),
            members: vec![id],
            original: vec![],
            tracks: vec![t.clone()],
            arcs: vec![],
        }],
    });
    app.state = Some(s.clone());
    app.selection.replace(Some(id));
    let ctx = egui::Context::default();
    let gesture = |app: &mut DesktopApp, modifiers| {
        for pressed in [true, false] {
            ctx.run_ui(
                egui::RawInput {
                    events: vec![
                        egui::Event::ModifiersChanged(modifiers),
                        egui::Event::Key {
                            key: Key::G,
                            physical_key: None,
                            pressed,
                            repeat: false,
                            modifiers,
                        },
                    ],
                    ..Default::default()
                },
                |ui| {
                    app.pcb_shortcuts(ui);
                    let r = ui.allocate_response(ui.available_size(), Sense::click());
                    let v = View {
                        pcb_origin: None,
                        rect: r.rect,
                        camera: Camera::fit(r.rect, bounds(&s, Tab::Pcb)),
                    };
                    let painter = ui.painter().clone();
                    app.pattern_canvas(ui, &r, &painter, &s, &v);
                },
            )
            .textures_delta
            .clear();
        }
    };
    for hidden in [true, false] {
        gesture(&mut app, Modifiers::SHIFT);
        assert_eq!(app.tuning.hide_gauge, hidden);
        assert!(!app.pcb_ui.grid_dialog);
    }
    gesture(&mut app, Modifiers::NONE);
    assert!(!app.tuning.hide_gauge);
    assert!(app.pcb_ui.grid_dialog);
}
