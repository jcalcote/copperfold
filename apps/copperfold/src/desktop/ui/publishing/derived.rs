use super::*;
#[derive(Default)]
pub(super) struct Placement {
    pub circle: bool,
    horizontal: bool,
    draft: Option<Object>,
    floating: bool,
    adjusting: Option<(eda_model::Id, Handle)>,
}
impl Placement {
    pub fn pending_section(&self) -> Option<Id> {
        self.draft
            .as_ref()
            .filter(|o| o.kind == Kind::Section)?
            .view
    }
    pub fn prompt(&self, k: Kind) -> String {
        if self.floating {
            "Click to place expansion · Esc cancels"
        } else if k == Kind::Section {
            if self.draft.is_some() {
                "Choose viewing direction"
            } else {
                "Pick assembly cut · Space toggles vertical / horizontal"
            }
        } else if self.draft.is_some() {
            "Set detail area size"
        } else {
            "Pick detail center on assembly, fabrication or drill view"
        }
        .into()
    }
}
impl Editor {
    pub(super) fn derived_input(&mut self, ui: &Ui, r: &egui::Response, z: f32, k: Kind) {
        if r.secondary_clicked() {
            self.clear_selection();
            return;
        }
        let state = &mut self.derived;
        if state.draft.is_none()
            && k == Kind::Section
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space))
        {
            state.horizontal = !state.horizontal;
        }
        let Some(pos) = r.hover_pos() else { return };
        let d = &mut self.book.documents[self.doc];
        let sh = &mut d.sheets[self.index];
        let screen = |[x, y]: [f64; 2]| r.rect.min + egui::vec2(x as f32, y as f32) * z;
        let p = (pos - r.rect.min) / z;
        let at = [p.x as f64, p.y as f64];
        let paint = ui.painter_at(r.rect);
        let t = egui::Stroke::new(1.5, Color32::from_rgb(226, 106, 12));
        let clicked =
            r.clicked() || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        let mut o = state.draft.clone().unwrap_or_else(|| Object::new(k, at));
        let Some((view, [a, b])) = sh
            .items
            .iter()
            .rev()
            .filter(|v| o.accepts_parent(v.kind))
            .find_map(|v| {
                let bounds = v.source_extent(&self.source)?;
                (o.view == Some(v.id)
                    || o.view.is_none()
                        && Rect::from_two_pos(screen(bounds[0]), screen(bounds[1])).contains(pos))
                .then_some((v, bounds))
            })
        else {
            return;
        };
        if state.draft.is_none() {
            if o.locate(&self.source, view, at).is_err() {
                return;
            }
            o.projection.label = sh.next_label();
            o.projection.circle = state.circle;
            o.projection.vertical = k == Kind::Section && !state.horizontal;
        }
        let Some(c) = o.marker(&self.source, view) else {
            return;
        };
        if k == Kind::Section {
            let i = usize::from(!o.projection.vertical);
            let mut ends = [a, b];
            for (n, p) in ends.iter_mut().enumerate() {
                p[i] = c[i];
                if state.draft.is_some() {
                    p[1 - i] += if n == 0 {
                        -pubdoc::Projection::CUT_REACH
                    } else {
                        pubdoc::Projection::CUT_REACH
                    };
                }
            }
            paint.line_segment(ends.map(screen), t);
            if state.draft.is_some() {
                if !state.floating {
                    o.projection.reverse = at[i] < c[i];
                }
                for p in ends {
                    let mut tail = screen(p);
                    tail[i] += pubdoc::Projection::CUT_REACH as f32
                        * z
                        * if o.projection.reverse { -1. } else { 1. };
                    paint.arrow(tail, screen(p) - tail, t);
                }
                o.size = [115_f64.min(sh.size[0] - 24.), 27.];
            }
        } else {
            paint.circle_stroke(screen(c), 4., t);
            if state.draft.is_some() && !state.floating {
                let (x, y) = ((at[0] - c[0]).abs(), (at[1] - c[1]).abs());
                let Some(base) = view.source_scale(&self.source) else {
                    return;
                };
                let diameter = 2. * (100. / base).min(2.);
                o.size = if state.circle {
                    [diameter * x.hypot(y); 2]
                } else {
                    [diameter * x, diameter * y]
                };
                if o.size.iter().any(|x| *x < 1. || *x > 3000.) {
                    return;
                }
                o.scale = view.source_scale(&self.source).map(|v| (2. * v).min(100.));
            }
            if state.draft.is_some() {
                let ratio = view.source_scale(&self.source).unwrap() / o.scale.unwrap();
                let size = egui::vec2(o.size[0] as f32, o.size[1] as f32) * z * ratio as f32;
                if state.circle {
                    paint.circle_stroke(screen(c), size.x / 2., t);
                } else {
                    paint.rect_stroke(
                        Rect::from_center_size(screen(c), size),
                        0.,
                        t,
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
        if state.floating {
            let center = motion::effective(ui, d.grid).position(at);
            o.at = std::array::from_fn(|i| center[i] - o.size[i] / 2.);
            let rect = Rect::from_min_size(
                screen(o.at),
                egui::vec2(o.size[0] as f32, o.size[1] as f32) * z,
            );
            if self
                .floating
                .show(ui, &self.source, &o, sh, d.variant, rect)
                && clicked
            {
                self.floating = Default::default();
                self.selected = Some(sh.items.len());
                sh.items.push(o);
                self.placing = None;
                *state = Default::default();
            }
        } else if clicked {
            state.floating = state.draft.is_some();
            state.draft = Some(o);
        }
    }
}

#[derive(Clone, Copy)]
enum Handle {
    Scale,
    Move { turn: bool },
    Crop,
}

struct Marker {
    center: Pos2,
    grip: Pos2,
    line: Option<[Pos2; 2]>,
    bounds: Rect,
    circle: bool,
    labels: Vec<Pos2>,
}
impl Marker {
    fn get(
        o: &Object,
        sh: &DrawingSheet,
        s: &ProjectState,
        screen: impl Fn([f64; 2]) -> Pos2,
    ) -> Option<Self> {
        if !matches!(o.kind, Kind::Section | Kind::Detail) {
            return None;
        }
        let parent = sh
            .items
            .iter()
            .find(|v| Some(v.id) == o.view && o.accepts_parent(v.kind))?;
        let center = o.marker(s, parent)?;
        let line = if o.kind == Kind::Section {
            let i = usize::from(!o.projection.vertical);
            let mut ends = parent.source_extent(s)?;
            for (n, p) in ends.iter_mut().enumerate() {
                p[i] = center[i];
                p[1 - i] += if n == 0 {
                    -pubdoc::Projection::CUT_REACH
                } else {
                    pubdoc::Projection::CUT_REACH
                };
            }
            Some(ends.map(&screen))
        } else {
            None
        };
        let ratio = parent.source_scale(s)? / o.source_scale(s)?;
        let corner = screen([
            center[0] + ratio * o.size[0] / 2.,
            center[1] - ratio * o.size[1] / 2.,
        ]);
        let center = screen(center);
        let bounds = Rect::from_center_size(center, (corner - center).abs() * 2.);
        let grip = if o.projection.circle {
            bounds.right_center()
        } else {
            corner
        };
        let labels = if o.projection.label == 0 {
            vec![]
        } else if let Some(line) = line {
            let sign = if o.projection.reverse { -1. } else { 1. };
            let axis = usize::from(!o.projection.vertical);
            let mut offset = Vec2::ZERO;
            offset[axis] = pubdoc::Projection::CUT_REACH as f32 * sign;
            offset.x += if axis == 0 { sign * 2. } else { 2. };
            let pixel = screen([f64::from(offset.x), f64::from(offset.y)]) - screen([0., 0.]);
            line.map(|pt| pt + pixel).to_vec()
        } else {
            vec![bounds.right_center() + (screen([2., 0.]) - screen([0., 0.]))]
        };
        Some(Self {
            labels,
            center,
            grip,
            line,
            bounds,
            circle: o.projection.circle,
        })
    }
    fn hit(&self, pos: Pos2) -> Option<Handle> {
        if self.labels.iter().any(|pt| pt.distance(pos) < 5.) && pos.distance(self.grip) > 5. {
            return Some(Handle::Move { turn: false });
        }
        let near = if let Some(line) = self.line {
            annotation::closest(pos, line).distance(pos) < 4.
                || line.iter().any(|end| pos.distance(*end) < 7.)
        } else if pos.distance(self.grip) < 6. {
            return Some(Handle::Crop);
        } else if self.circle {
            (pos.distance(self.center) - self.bounds.width() / 2.).abs() < 4.
        } else {
            self.bounds.expand(4.).contains(pos) && !self.bounds.shrink(4.).contains(pos)
        };
        (near || pos.distance(self.center) < 5.).then_some(Handle::Move { turn: false })
    }
}

fn marker_at(
    sh: &DrawingSheet,
    s: &ProjectState,
    screen: impl Fn([f64; 2]) -> Pos2,
    pos: Pos2,
) -> Option<(usize, Handle)> {
    sh.items
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, o)| Marker::get(o, sh, s, &screen)?.hit(pos).map(|h| (i, h)))
}

/// Resolve the child marker before its parent for both pointer buttons.
pub(super) fn context_target(
    sh: &DrawingSheet,
    s: &ProjectState,
    screen: impl Fn([f64; 2]) -> Pos2,
    pos: Pos2,
    hit: impl Fn(&Object) -> bool,
) -> Option<usize> {
    marker_at(sh, s, screen, pos)
        .map(|(i, _)| i)
        .or_else(|| sh.items.iter().rposition(hit))
}

impl Editor {
    pub(super) fn adjust_view(&mut self, ui: &Ui, r: &egui::Response, z: f32, c: &Preview) -> bool {
        let d = &mut self.book.documents[self.doc];
        let sh = &mut d.sheets[self.index];
        let s = &self.source;
        let screen = |[x, y]: [f64; 2]| r.rect.min + egui::vec2(x as f32, y as f32) * z;
        let paint = ui.painter_at(r.rect);
        let blue = Color32::from_rgb(16, 112, 213);
        let start = r.drag_started_by(egui::PointerButton::Primary);
        let pickup = if start {
            ui.input(|i| i.pointer.press_origin())
        } else if r.clicked() {
            r.interact_pointer_pos()
        } else {
            None
        };
        let mut handle = None;
        if let Some(i) = self.selected
            && let Some(o) = sh.items.get(i)
            && o.kind.has_title()
            && !self.captions.active(o)
            && self.title_selection.is_none()
        {
            let [[_, t], [right, _]] = c
                .board_extents
                .get(&o.id)
                .copied()
                .unwrap_or([[0., 0.], o.size]);
            let corner = screen([o.at[0] + right, o.at[1] + t]);
            let square =
                |p| paint.rect_filled(Rect::from_center_size(p, Vec2::splat(9.)), 1., blue);
            square(corner);
            if pickup.is_some_and(|p| p.distance(corner) <= 7.) {
                handle = Some((i, Handle::Scale));
            }
            if let Some(m) = Marker::get(o, sh, s, screen) {
                if let Some(line) = m.line {
                    square(line[0]);
                } else {
                    square(m.center);
                    square(m.grip);
                }
            }
        }
        if handle.is_none()
            && let Some(pos) = pickup
            && !ui.input(|i| i.modifiers.ctrl || i.modifiers.shift)
        {
            handle = marker_at(sh, s, screen, pos);
        }
        if let Some((i, h)) = handle {
            self.selected = Some(i);
            self.captions = Default::default();
            self.title_selection = None;
            self.group.clear();
            if !start {
                return true;
            }
            self.derived.adjusting = Some((sh.items[i].id, h));
        }
        let Some((id, mut h)) = self.derived.adjusting else {
            return false;
        };
        let Some(i) = self.selected.filter(|i| sh.items[*i].id == id) else {
            self.derived.adjusting = None;
            return false;
        };
        let o = &sh.items[i];
        if o.kind == Kind::Section
            && let Handle::Move { turn } = &mut h
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space))
        {
            *turn = !*turn;
            self.derived.adjusting = Some((id, h));
        }
        if r.drag_stopped() {
            self.derived.adjusting = None;
        }
        let Some(pos) = ui.input(|i| i.pointer.latest_pos()) else {
            return true;
        };
        let raw = (pos - r.rect.min) / z;
        let at = motion::effective(ui, d.grid).position([raw.x as f64, raw.y as f64]);
        let mut trial = o.clone();
        let stroke = egui::Stroke::new(1.6, blue);
        if matches!(h, Handle::Scale) {
            let [a, b] = c
                .board_extents
                .get(&id)
                .copied()
                .unwrap_or([[0.; 2], o.size]);
            let warning = c.view_scales.get(&id).map_or(0., |v| v.warning_height);
            let base = c
                .view_scales
                .get(&id)
                .map(|v| v.factor)
                .or_else(|| o.source_scale(s))
                .unwrap_or(1.);
            let [w, height] = [b[0] - a[0], b[1] - a[1] - warning];
            let fixed = [o.at[0] + a[0], o.at[1] + b[1]];
            let ratio = ((at[0] - fixed[0]) * w + (fixed[1] - at[1] - warning) * height)
                / (w * w + height * height);
            let scale = (base * ratio).clamp(0.001, 100.);
            let ratio = scale / base;
            trial.custom_scale = true;
            trial.scale = Some(scale);
            let span = [w * ratio, height * ratio + warning];
            let pad = if o.kind.planar() && o.kind != Kind::Detail {
                properties::padding(o.kind)
            } else {
                0.
            };
            trial.size = span.map(|v| v + pad);
            trial.at = [fixed[0] - pad / 2., fixed[1] - span[1] - pad / 2.];
            if o.projection.circle {
                trial.size[1] = trial.size[0];
            }
            paint.rect_stroke(
                Rect::from_two_pos(
                    screen(fixed),
                    screen([fixed[0] + span[0], fixed[1] - span[1]]),
                ),
                0.,
                stroke,
                egui::StrokeKind::Outside,
            );
            paint.text(
                pos,
                egui::Align2::RIGHT_BOTTOM,
                format!("{scale:.3} ×"),
                egui::FontId::proportional(14.),
                blue,
            );
        } else if let Some(parent) = sh
            .items
            .iter()
            .find(|v| Some(v.id) == o.view && o.accepts_parent(v.kind))
        {
            let Some([a, b]) = parent.source_extent(s) else {
                return true;
            };
            if let Handle::Move { turn } = h {
                trial.projection.vertical ^= turn;
                let mut target = at;
                if !turn
                    && let Some(origin) = ui.input(|i| i.pointer.press_origin())
                    && let Some(center) = o.marker(s, parent)
                {
                    let delta = (pos - origin) / z;
                    target = motion::effective(ui, d.grid).position([
                        center[0] + f64::from(delta.x),
                        center[1] + f64::from(delta.y),
                    ]);
                }
                let target = [0, 1].map(|j| target[j].clamp(a[j], b[j]));
                if trial.locate(s, parent, target).is_err() {
                    return true;
                }
            } else {
                let m = o.marker(s, parent).unwrap();
                let ratio = o.source_scale(s).unwrap() / parent.source_scale(s).unwrap();
                let delta = [0, 1].map(|j| 2. * (at[j] - m[j]).abs() * ratio);
                trial.size = if o.projection.circle {
                    [delta[0].hypot(delta[1]); 2]
                } else {
                    delta
                };
                trial.at = [0, 1].map(|j| o.center()[j] - trial.size[j] / 2.);
                trial.scale = o.source_scale(s);
            }
            if let Some(marker) = Marker::get(&trial, sh, s, screen) {
                if let Some(line) = marker.line {
                    paint.line_segment(line, stroke);
                    for pt in line {
                        let mut offset = Vec2::ZERO;
                        offset[usize::from(!trial.projection.vertical)] =
                            pubdoc::Projection::CUT_REACH as f32
                                * z
                                * if o.projection.reverse { -1. } else { 1. };
                        paint.arrow(pt + offset, -offset, stroke);
                    }
                } else if marker.circle {
                    paint.circle_stroke(marker.center, marker.bounds.width() / 2., stroke);
                } else {
                    paint.rect_stroke(marker.bounds, 0., stroke, egui::StrokeKind::Inside);
                }
            }
        }
        if r.drag_stopped() {
            if trial.size.iter().all(|v| (1.0..=3000.).contains(v)) {
                sh.items[i] = trial;
            } else {
                self.error = "View size must be between 1 and 3000 mm.".into();
            }
        }
        true
    }
}

#[test]
fn item_properties_and_primary_pick_agree_on_detail_and_section_inside_parent() {
    let s = eda_engine::fixture::power_io();
    let mut sh = DrawingSheet::blank("Picked");
    let mut parent = Object::new(Kind::Assembly, [20., 25.]);
    parent.scale = Some(1.);
    let [x, y] = parent.center();
    let mut detail = Object::new(Kind::Detail, [180., 45.]);
    detail.size = [24.; 2];
    detail.scale = Some(2.);
    detail.projection.circle = true;
    detail.locate(&s, &parent, [x - 12., y]).unwrap();
    let mut cut = Object::new(Kind::Section, [15., 144.]);
    cut.projection.vertical = true;
    cut.locate(&s, &parent, [x + 12., y]).unwrap();
    sh.items = vec![parent, detail, cut];
    let screen = |[a, b]: [f64; 2]| egui::pos2(a as f32 * 3., b as f32 * 3.);
    for (at, index) in [
        ([x - 12., y], 1),
        ([x - 6., y], 1),
        ([x + 12., y + 6.], 2),
        ([x, y + 10.], 0),
    ] {
        let pos = screen(at);
        let target = context_target(&sh, &s, screen, pos, |o| o.kind == Kind::Assembly);
        assert_eq!(target, Some(index));
        assert_eq!(
            target,
            marker_at(&sh, &s, screen, pos).map(|(i, _)| i).or(Some(0))
        );
    }
}
