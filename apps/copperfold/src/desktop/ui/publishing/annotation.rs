//! Keep incomplete picks out of the drawing, undo history and output jobs.
use super::*;
use egui::{Pos2, Stroke};

#[derive(Default)]
pub(super) struct Picks {
    view: Option<eda_model::Id>,
    keys: Vec<String>,
    fraction: Option<f64>,
    label: Option<[f64; 2]>,
    message: String,
}

pub(super) fn closest(pos: Pos2, [a, b]: [Pos2; 2]) -> Pos2 {
    let d = b - a;
    a + d * ((pos - a).dot(d) / d.length_sq().max(0.001)).clamp(0., 1.)
}

pub(super) fn nearest<'a, 'v>(
    features: &'a [Feature],
    views: &'v [Object],
    picks: &Picks,
    k: Kind,
    pos: Pos2,
    screen: impl Fn([f64; 2]) -> Pos2,
    painter: &egui::Painter,
) -> Option<(&'v Object, &'a Feature)> {
    let mut best = None;
    let mut distance = 11.;
    for v in views
        .iter()
        .rev()
        .filter(|v| v.kind.planar() && picks.view.is_none_or(|id| id == v.id))
    {
        for f in features.iter().filter(|f| f.pickable()) {
            let Some(at) = f.target(v, k) else {
                continue;
            };
            let center = screen(at);
            if matches!(k, Kind::Diameter | Kind::Radius)
                && let Some(radius) = f.rim(v)
            {
                let r = screen([at[0] + radius, at[1]]).distance(center);
                let diff = (pos.distance(center) - r).abs();
                if diff < distance {
                    distance = diff;
                    best = Some((v, f, None, center));
                }
            }
            if !f.copper_rim() && pos.distance(center) < distance {
                distance = pos.distance(center);
                best = Some((v, f, None, center));
            }
            for edge in f.edge(v).into_iter().chain(f.projection_edges(v)) {
                let [a, b] = edge.map(&screen);
                let pt = closest(pos, [a, b]);
                if pos.distance(pt) < distance {
                    distance = pos.distance(pt);
                    best = Some((v, f, Some([a, b]), pt));
                }
            }
        }
    }
    best.map(|(v, f, edge, pt)| {
        let stroke = Stroke::new(2., Color32::from_rgb(232, 110, 10));
        if matches!(k, Kind::Diameter | Kind::Radius)
            && let Some(radius) = f.rim(v)
        {
            painter.circle_stroke(pt, screen([radius, 0.]).distance(screen([0., 0.])), stroke);
        }
        if let Some(e) = edge {
            painter.line_segment(e, stroke);
        }
        let pt = if k == Kind::FeatureControl && f.edge(v).is_none() {
            f.target(v, k).map(&screen).unwrap_or(pt)
        } else {
            pt
        };
        painter.circle_stroke(pt, 5., stroke);
        painter.text(
            pt + egui::vec2(8., -8.),
            egui::Align2::LEFT_BOTTOM,
            &f.name,
            egui::FontId::proportional(14.),
            Color32::DARK_RED,
        );
        (v, f)
    })
}

pub(super) fn paint_grid(ui: &Ui, paper: egui::Rect, z: f32, grid: pubdoc::DrawingGrid) {
    if !grid.visible {
        return;
    }
    let painter = ui.painter_at(paper);
    let clip = painter.clip_rect();
    let mut step = grid.spacing() as f32 * z;
    if !clip.is_positive() || !step.is_finite() || step <= 0. {
        return;
    }
    while step < 5. {
        step *= 10.;
    }
    for axis in 0..2 {
        let start = ((clip.min[axis] - paper.min[axis]) / step).ceil() as i32;
        let end = ((clip.max[axis] - paper.min[axis]) / step).floor() as i32;
        for i in start..=end {
            let mut line = [clip.min, clip.max];
            for p in &mut line {
                p[axis] = paper.min[axis] + i as f32 * step;
            }
            if i % 10 == 0 {
                painter.line_segment(line, Stroke::new(0.7, Color32::from_black_alpha(26)));
            } else {
                painter.extend(egui::Shape::dotted_line(
                    &line,
                    Color32::from_black_alpha(26),
                    5.,
                    0.7,
                ));
            }
        }
    }
}

fn orientation(k: Kind, points: &[[f64; 2]]) -> Kind {
    if k == Kind::Horizontal
        && points.len() == 2
        && (points[0][1] - points[1][1]).abs() > (points[0][0] - points[1][0]).abs()
    {
        Kind::Vertical
    } else {
        k
    }
}

impl Editor {
    pub(super) fn prompt(&self) -> String {
        let Some(k) = self.placing else {
            return String::new();
        };
        if matches!(k, Kind::Section | Kind::Detail) {
            return self.derived.prompt(k);
        }
        if k.graphical() {
            return self.sketch.prompt(k);
        }
        let p = &self.pending;
        let step = if !p.message.is_empty() {
            p.message.clone()
        } else if p.label.is_some() {
            "Pick another component of the same BOM item or right-click to finish callout".into()
        } else if p.keys.len() == 1
            && p.keys[0].starts_with("edge:")
            && matches!(k, Kind::Horizontal | Kind::Aligned)
        {
            "Click to measure this edge or pick a second feature".into()
        } else if k == Kind::Angular
            && p.keys.len() == 2
            && p.keys.iter().all(|k| k.starts_with("edge:"))
        {
            "Position angle text".into()
        } else if p.keys.len() < k.targets() {
            format!(
                "Pick visible feature {} of {}",
                p.keys.len() + 1,
                k.targets()
            )
        } else if k.targets() > 0 {
            "Position text".into()
        } else {
            "Click or Enter to place".into()
        };
        let tool = match k {
            Kind::Horizontal => "Linear Dimension".into(),
            Kind::Balloon => "Callout".into(),
            _ => format!("{k:?}"),
        };
        format!("{tool} · {step} · Esc to cancel")
    }
    fn finish_annotation(&mut self, mut k: Kind, at: [f64; 2]) {
        let d = &self.book.documents[self.doc];
        let defaults = if k == Kind::Angular {
            &d.angle_defaults
        } else {
            &d.dimension_defaults
        }
        .clone();
        let p = std::mem::take(&mut self.pending);
        let items = &mut self.book.documents[self.doc].sheets[self.index].items;
        let Some(view) = items.iter().find(|v| Some(v.id) == p.view) else {
            return;
        };
        let point = |key: &String| {
            self.features
                .as_ref()?
                .iter()
                .find(|f| &f.key == key)?
                .target(view, k)
        };
        let Some(points) = p.keys.iter().map(point).collect::<Option<Vec<_>>>() else {
            return;
        };
        k = orientation(k, &points);
        let mut o = Object::new(k, at);
        if k == Kind::Datum {
            o.text = ('A'..='Z')
                .find(|c| {
                    !items
                        .iter()
                        .any(|i| i.kind == Kind::Datum && i.text == c.to_string())
                })
                .map(|c| c.to_string())
                .unwrap_or_default();
        }
        if k.measurement() {
            o.dimension = defaults;
        }

        o.control.edge_fraction = p.fraction;
        o.anchors = p.keys;
        o.view = p.view;
        self.selected = Some(items.len());
        items.push(o);
    }
    pub(super) fn annotation(&mut self, ui: &mut Ui, r: &egui::Response, z: f32, k: Kind) {
        if r.secondary_clicked() {
            if let Some(at) = self.pending.label {
                self.finish_annotation(k, at);
            } else {
                self.clear_selection();
            }
            return;
        }
        let Some(pos) = r.hover_pos() else {
            return;
        };
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        let screen = |[x, y]: [f64; 2]| r.rect.min + egui::vec2(x as f32, y as f32) * z;
        let point = (pos - r.rect.min) / z;
        let at = [point.x as f64, point.y as f64];
        let clicked =
            r.clicked() || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let p = &mut self.pending;
        let d = &self.book.documents[self.doc];
        let items = &d.sheets[self.index].items;
        let features = self.features.as_deref().unwrap_or_default();
        let find = |key: &String| features.iter().find(|f| &f.key == key);
        let two_edges = k == Kind::Angular
            && p.keys.len() == 2
            && p.keys.iter().all(|key| key.starts_with("edge:"));
        let positioning = (two_edges || p.keys.len() == k.targets()) && p.label.is_none();
        let hit = if positioning {
            None
        } else {
            nearest(features, items, p, k, pos, screen, ui.painter())
        };
        if !positioning
            && hit.is_none()
            && p.keys.len() == 1
            && matches!(k, Kind::Horizontal | Kind::Aligned)
            && let Some(view) = items.iter().find(|v| Some(v.id) == p.view)
            && let Some(edge) = find(&p.keys[0])
            && let Some([a, b]) = edge.edge(view)
            && let Some(keys) = edge.ends(features)
        {
            let at = motion::effective(ui, d.grid).position(at);
            let kind = if (a[0] - b[0]).abs() > 1e-6 && (a[1] - b[1]).abs() > 1e-6 {
                Kind::Aligned
            } else {
                orientation(k, &[a, b])
            };
            for line in pubdoc::Linear::new(kind, a, b)
                .styled(&d.dimension_defaults)
                .segments(at)
            {
                ui.painter()
                    .line_segment(line.map(screen), Stroke::new(1., Color32::DARK_BLUE));
            }
            if clicked {
                p.keys = keys.into();
                self.finish_annotation(kind, at);
            }
            return;
        }
        let at = if positioning {
            motion::effective(ui, d.grid).position(at)
        } else {
            at
        };
        if let Some(view) = items.iter().find(|v| Some(v.id) == p.view) {
            let points: Vec<_> = p
                .keys
                .iter()
                .filter_map(|key| {
                    find(key)?
                        .attachment(view, p.fraction)
                        .or_else(|| find(key)?.target(view, k))
                })
                .collect();
            let stroke = Stroke::new(1., Color32::DARK_BLUE);
            if positioning
                && matches!(k, Kind::Horizontal | Kind::Vertical | Kind::Aligned)
                && let [a, b] = points.as_slice()
                && a != b
            {
                let linear = pubdoc::Linear::new(orientation(k, &points), *a, *b);
                for line in linear.styled(&d.dimension_defaults).segments(at) {
                    ui.painter().line_segment(line.map(screen), stroke);
                }
            } else {
                for q in points {
                    ui.painter()
                        .line_segment([screen(q), screen(p.label.unwrap_or(at))], stroke);
                }
            }
            if positioning {
                ui.painter().circle_stroke(screen(at), 4., stroke);
            }
        }
        if positioning {
            if clicked {
                if k == Kind::Balloon {
                    p.label = Some(at);
                } else {
                    self.finish_annotation(k, at);
                }
            }
            return;
        }

        if !clicked {
            return;
        }
        let Some((v, f)) = hit else {
            p.message = "Choose highlighted geometry in the same view".into();
            return;
        };
        if k == Kind::Angular
            && let Some(a) = p.keys.first().and_then(find).and_then(|f| f.edge(v))
            && let Some(b) = f.edge(v)
            && pubdoc::angle_sector(a, b, at).is_none()
        {
            p.message = "Select a nonparallel second edge".into();
            return;
        }
        if p.keys.contains(&f.key) {
            p.message = "Choose a different feature".into();
            return;
        }
        if p.label.is_some() {
            let variant = d
                .variant
                .and_then(|id| self.source.manifest.variants.get(&id));
            let rows = eda_engine::assembly::bom_for(&self.source, variant, true);
            if !rows.iter().any(|row| {
                row.designators.contains(&f.name)
                    && find(&p.keys[0]).is_some_and(|a| row.designators.contains(&a.name))
            }) {
                p.message = "Different BOM item. Right-click to finish current callout".into();
                return;
            }
        }
        p.message.clear();
        if matches!(k, Kind::Datum | Kind::SurfaceFinish | Kind::FeatureControl) {
            p.fraction = f.fraction(v, at);
        }
        p.view = Some(v.id);
        p.keys.push(f.key.clone());
        if k == Kind::Center {
            self.finish_annotation(k, at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn line_hits_stop_at_the_end_marks() {
        let line = [egui::pos2(25., 40.), egui::pos2(25., 95.)];
        assert_eq!(closest(egui::pos2(26., 60.), line), egui::pos2(25., 60.));
        assert_eq!(closest(egui::pos2(25., 39.), line), line[0]);
        assert_eq!(closest(egui::pos2(25., 110.), line), line[1]);
        assert_eq!(closest(line[0], [line[1]; 2]), line[1]);
    }
    #[test]
    fn tutorial_picks_edges_on_second_view_and_locks_to_that_view() {
        let s = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )
        .unwrap();
        let features = pubdoc::features(&s);
        let views = [
            Object::new(Kind::Fabrication, [10., 20.]),
            Object::new(Kind::Assembly, [155., 20.]),
        ];
        let screen = |[x, y]: [f64; 2]| egui::pos2(x as f32 * 3., y as f32 * 3.);
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let painter = ui.ctx().debug_painter();
            let mut picks = Picks::default();
            for v in [&views[1], &views[0]] {
                let edge = features.iter().find_map(|f| f.edge(v)).unwrap();
                let point = screen(edge[0]).lerp(screen(edge[1]), 0.28);
                let hit = nearest(
                    &features,
                    &views,
                    &picks,
                    Kind::Horizontal,
                    point,
                    screen,
                    &painter,
                );
                if picks.view.is_none() {
                    let (view, f) = hit.unwrap();
                    assert_eq!(view.id, views[1].id);
                    assert_eq!(f.edge(v), Some(edge));
                    picks.view = Some(view.id);
                } else {
                    assert!(hit.is_none());
                }
            }
        });
        output.textures_delta.clear();
    }
}
