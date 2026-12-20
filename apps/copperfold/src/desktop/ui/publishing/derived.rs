use super::*;
#[derive(Default)]
pub(super) struct Placement {
    pub circle: bool,
    horizontal: bool,
    draft: Option<Object>,
    floating: bool,
    adjusting: Option<(eda_model::Id, bool)>,
}
impl Placement {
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
            o.projection.circle = state.circle;
            o.projection.vertical = k == Kind::Section && !state.horizontal;
        }
        let Some(c) = o.marker(&self.source, view) else {
            return;
        };
        if k == Kind::Section {
            let i = usize::from(!o.projection.vertical);
            let mut ends = [a, b];
            for p in &mut ends {
                p[i] = c[i];
            }
            paint.line_segment(ends.map(screen), t);
            if state.draft.is_some() && !state.floating {
                o.projection.reverse = at[i] < c[i];
                for p in ends {
                    let mut tail = screen(p);
                    tail[i] += if o.projection.reverse { -18. } else { 18. };
                    paint.arrow(tail, screen(p) - tail, t);
                }
                o.size = [115., 27.];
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
            let center = d.grid.position(at);
            o.at = std::array::from_fn(|i| center[i] - o.size[i] / 2.);
            if state.circle {
                paint.circle_stroke(screen(center), o.size[0] as f32 * z / 2., t);
            } else {
                paint.rect_stroke(
                    Rect::from_min_size(
                        screen(o.at),
                        egui::vec2(o.size[0] as f32, o.size[1] as f32) * z,
                    ),
                    0.,
                    t,
                    egui::StrokeKind::Inside,
                );
            }
            if clicked {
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
impl Placement {
    /// Drag a selected child's target on the parent, or resize the expansion.
    /// Nothing enters the book before release.
    pub fn adjust(
        &mut self,
        ui: &Ui,
        r: &egui::Response,
        z: f32,
        s: &ProjectState,
        sh: &mut DrawingSheet,
        i: usize,
    ) -> bool {
        let o = &sh.items[i];
        if !matches!(o.kind, Kind::Section | Kind::Detail) {
            return false;
        }
        let Some(parent) = sh
            .items
            .iter()
            .find(|v| Some(v.id) == o.view && o.accepts_parent(v.kind))
        else {
            return false;
        };
        let Some(mut center) = o.marker(s, parent) else {
            return false;
        };
        let Some([a, b]) = parent.source_extent(s) else {
            return false;
        };
        let axis = usize::from(!o.projection.vertical);
        if o.kind == Kind::Section {
            center[1 - axis] = a[1 - axis] - 4.;
        }
        let screen = |[x, y]: [f64; 2]| r.rect.min + egui::vec2(x as f32, y as f32) * z;
        let paint = ui.painter_at(r.rect);
        let top_right = [o.at[0] + o.size[0], o.at[1]];
        for (pt, resize) in [(center, false), (top_right, true)] {
            let rect = Rect::from_center_size(screen(pt), Vec2::splat(9.));
            paint.rect_filled(rect, 1., Color32::BLUE);
            if r.drag_started_by(egui::PointerButton::Primary)
                && ui
                    .input(|s| s.pointer.press_origin())
                    .is_some_and(|v| rect.expand(2.).contains(v))
            {
                self.adjusting = Some((o.id, resize));
            }
        }
        let Some((id, resize)) = self.adjusting else {
            return false;
        };
        if r.drag_stopped() || id != o.id {
            self.adjusting = None;
        }
        if id != o.id {
            return false;
        }
        let Some(pos) = ui.input(|i| i.pointer.latest_pos()) else {
            return true;
        };
        let p = (pos - r.rect.min) / z;
        let mut trial = o.clone();
        let stroke = egui::Stroke::new(1.5, Color32::BLUE);
        if resize {
            let ratio = ((p.x as f64 - o.at[0]) / o.size[0]).clamp(
                1. / o.size[0].min(o.size[1]),
                3000. / o.size[0].max(o.size[1]),
            );
            trial.size = o.size.map(|x| x * ratio);
            trial.at[1] += o.size[1] - trial.size[1];
            if o.kind == Kind::Detail {
                trial.scale = o.source_scale(s).map(|v| (v * ratio).clamp(0.001, 100.));
            }
            paint.rect_stroke(
                Rect::from_min_size(
                    screen(trial.at),
                    egui::vec2(trial.size[0] as f32, trial.size[1] as f32) * z,
                ),
                0.,
                stroke,
                egui::StrokeKind::Inside,
            );
        } else {
            let target = [
                (p.x as f64).clamp(a[0], b[0]),
                (p.y as f64).clamp(a[1], b[1]),
            ];
            if trial.locate(s, parent, target).is_err() {
                return true;
            }
            if o.kind == Kind::Section {
                let mut ends = [a, b];
                for p in &mut ends {
                    p[axis] = target[axis];
                }
                paint.line_segment(ends.map(screen), stroke);
            } else {
                let ratio =
                    (parent.source_scale(s).unwrap() / o.source_scale(s).unwrap()) as f32 * z;
                let size = egui::vec2(o.size[0] as f32, o.size[1] as f32) * ratio;
                if o.projection.circle {
                    paint.circle_stroke(screen(target), size.x / 2., stroke);
                } else {
                    paint.rect_stroke(
                        Rect::from_center_size(screen(target), size),
                        0.,
                        stroke,
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
        if r.drag_stopped() {
            sh.items[i] = trial;
        }
        true
    }
}
