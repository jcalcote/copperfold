use super::*;
use eda_engine::custom_land;
use eda_model::{
    Footprint,
    schematic::{Aperture, PadProcess},
};
const METAL: Color32 = Color32::from_rgb(192, 105, 54);
const MASK: Color32 = Color32::from_rgb(204, 124, 211);

pub(crate) struct ShapeEdit {
    points: Vec<Point>,
    selected: usize,
    extent: f32,
    dragging: bool,
    error: String,
    fields: Edits,
}

fn relative(fp: &Footprint, p: &FootprintPad) -> Vec<Point> {
    custom_land::contours(fp, p, 0)
        .into_iter()
        .next()
        .unwrap_or_default()
        .into_iter()
        .map(|v| Point::new(v.x - p.position.x, v.y - p.position.y))
        .collect()
}

fn extent(path: &[Point]) -> f32 {
    path.iter()
        .map(|p| p.x.unsigned_abs().max(p.y.unsigned_abs()))
        .max()
        .unwrap_or(1)
        .max(1) as f32
}

pub(crate) fn preview(
    ui: &mut egui::Ui,
    fp: &Footprint,
    p: &FootprintPad,
    rotation: impl Into<eda_model::Angle> + Copy,
    bottom: bool,
) {
    let path = relative(fp, p);
    let (r, paint) = ui.allocate_painter(Vec2::new(ui.available_width(), 128.), Sense::hover());
    let c = r.rect.center();
    let k = 0.43 * r.rect.width().min(r.rect.height()) / extent(&path);
    let screen = |v| {
        let q = geometry::rotate(v, rotation, bottom);
        c + Vec2::new(q.x as f32, -q.y as f32) * k
    };
    paint.rect_filled(r.rect, 3., Color32::from_rgb(20, 30, 37));
    let points: Vec<_> = path.into_iter().map(screen).collect();
    paint.add(egui::Shape::mesh(super::super::board_fill(&points, METAL)));
    cross(&paint, c);
}
fn cross(p: &egui::Painter, c: Pos2) {
    for d in [Vec2::X, Vec2::Y] {
        p.line_segment([c - d * 9., c + d * 9.], (1.5, Color32::LIGHT_BLUE));
    }
}

impl ShapeEdit {
    pub(crate) fn new(fp: &Footprint, p: &FootprintPad) -> Self {
        let points = relative(fp, p);
        Self {
            extent: extent(&points),
            points,
            selected: 0,
            dragging: false,
            error: String::new(),
            fields: Default::default(),
        }
    }
    fn insert(&mut self, i: usize) {
        let n = self.points.len();
        let a = self.points[i];
        let b = self.points[(i + 1) % n];
        self.selected = i + 1;
        self.points
            .insert(i + 1, Point::new((a.x + b.x) / 2, (a.y + b.y) / 2));
    }
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        fp: &mut Footprint,
        index: usize,
        grid: &mut f64,
    ) -> bool {
        let wide = ui.available_width() >= 570.;
        let stack = |ui: &mut egui::Ui, grid: &mut f64, fp: &Footprint| {
            let Some(p) = fp.pads.get(index) else {
                return;
            };
            ui.horizontal_wrapped(|ui| {
                ui.strong("Pad Stack");
                ui.label(format!("Pad {}", p.number));
            });
            if wide {
                ui.label(&fp.name);
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.selectable_label(true, "Top Layer")
                    .on_hover_text("Editing local copper");
                ui.strong("Custom Shape");
            });
            ui.small(format!(
                "Anchor {:.4} × {:.4} mm",
                length(p.width),
                length(p.height)
            ));
            if wide {
                ui.separator();
            }
            super::process(ui, p);
            let count = fp.mask_artwork.iter().filter(|m| rectangle(m)).count();
            if count != 0 {
                ui.colored_label(MASK, format!("Independent mask × {count}"));
            }
            if wide {
                ui.separator();
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Snap grid");
                ui.add(
                    egui::DragValue::new(grid)
                        .range(0.01..=10.)
                        .speed(0.01)
                        .suffix(" mm"),
                );
            });
            if wide {
                ui.small("Mask outlines show the opening before editing. Rule preview uses zero expansion.");
                ui.small(
                    "Drag a corner or midpoint. X and Y are relative to the origin. Esc cancels.",
                );
            }
        };
        if !wide {
            stack(ui, grid, fp);
            return self.canvas(ui, fp, index, *grid, false);
        }
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(216.);
                stack(ui, grid, fp);
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                self.canvas(ui, fp, index, *grid, true)
            })
            .inner
        })
        .inner
    }

    fn canvas(
        &mut self,
        ui: &mut egui::Ui,
        fp: &mut Footprint,
        index: usize,
        grid: f64,
        wide: bool,
    ) -> bool {
        let Some(p) = fp.pads.get(index) else {
            return true;
        };
        if self.points.len() < 3 {
            return true;
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong("Edit Shape");
            if !wide {
                ui.small("Mask before edit · Rule preview 0 mm");
            }
        });
        let (r, paint) = ui.allocate_painter(
            Vec2::new(ui.available_width(), if wide { 320. } else { 185. }),
            Sense::click_and_drag(),
        );
        let c = r.rect.center();
        let k = 0.42 * r.rect.width().min(r.rect.height()) / self.extent;
        let screen = |v: Point| c + Vec2::new(v.x as f32, -v.y as f32) * k;
        paint.rect_filled(r.rect, 3., Color32::from_rgb(20, 30, 37));
        // Draw the same origin-centred lattice used by drag snapping.
        let spacing = mm(grid) as f32 * k;
        let step = spacing * (5. / spacing).ceil().max(1.);
        if step.is_finite() && step > 0. {
            let count = (r.rect.size() * (0.5 / step)).ceil();
            for axis in [Vec2::X, Vec2::Y] {
                let n = axis.dot(count) as i32;
                for j in -n..=n {
                    let d = axis.rot90() * r.rect.size();
                    let at = c + axis * (step * j as f32);
                    paint.line_segment(
                        [at - d, at + d],
                        (1., Color32::from_gray(if j == 0 { 96 } else { 58 })),
                    );
                }
            }
        }
        let n = self.points.len();
        let points: Vec<_> = self.points.iter().copied().map(screen).collect();
        let mid = |i: usize| points[i].lerp(points[(i + 1) % n], 0.5);
        paint.add(egui::Shape::mesh(super::super::board_fill(&points, METAL)));
        paint.add(egui::Shape::closed_line(
            points.clone(),
            (1., Color32::GOLD),
        ));
        let outline = |vertices: &[Point], color, width| {
            let path: Vec<_> = vertices
                .iter()
                .map(|v| screen(Point::new(v.x - p.position.x, v.y - p.position.y)))
                .collect();
            paint.add(egui::Shape::closed_line(path, (width, color)));
        };
        if !p.process.is_some_and(|w| w.mask == Aperture::Closed) {
            for ring in custom_land::contours(fp, p, p.mask_expansion.unwrap_or_default()) {
                outline(&ring, Color32::from_rgb(237, 181, 244), 1.5);
            }
        }
        for m in fp.mask_artwork.iter().filter(|m| rectangle(m)) {
            outline(&m.vertices, MASK, 2.5);
        }
        cross(&paint, c);
        for (i, &v) in points.iter().enumerate() {
            paint.circle_filled(mid(i), 3., Color32::LIGHT_BLUE);
            paint.rect_filled(
                egui::Rect::from_center_size(v, Vec2::splat(8.)),
                1.,
                if i == self.selected {
                    Color32::YELLOW
                } else {
                    Color32::WHITE
                },
            );
        }
        if (r.clicked() || r.drag_started())
            && let Some(pos) = ui
                .input(|i| i.pointer.press_origin())
                .or_else(|| r.interact_pointer_pos())
        {
            self.dragging = false;
            if let Some((i, m, _)) = (0..n)
                .flat_map(|i| {
                    [
                        (i, false, points[i].distance(pos)),
                        (i, true, mid(i).distance(pos)),
                    ]
                })
                .filter(|(_, _, d)| *d < 9.)
                .min_by(|a, b| a.2.total_cmp(&b.2))
            {
                self.fields.discard(p.id);
                if m {
                    self.insert(i);
                } else {
                    self.selected = i;
                }
                self.dragging = r.drag_started();
                self.error.clear();
            }
        }
        if self.dragging
            && let Some(pos) = r.interact_pointer_pos()
        {
            let d = (pos - c) / k;
            let snap = |v: f32| {
                let step = mm(grid).max(1);
                (v as f64 / step as f64).round() as i64 * step
            };
            self.points[self.selected] = Point::new(snap(d.x), snap(-d.y));
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.dragging = false;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Vertex");
            let mut number = self.selected + 1;
            if ui
                .add(egui::DragValue::new(&mut number).range(1..=self.points.len()))
                .changed()
            {
                self.selected = number - 1;
                self.fields.discard(p.id);
            }
            let v = &mut self.points[self.selected];
            self.fields.field(ui, p.id, "X", &mut v.x);
            self.fields.field(ui, p.id, "Y", &mut v.y);
            if ui.button("Add Vertex").clicked() {
                self.insert(self.selected);
            }
            if ui
                .add_enabled(self.points.len() > 3, egui::Button::new("Remove Vertex"))
                .clicked()
            {
                self.points.remove(self.selected);
                self.selected %= self.points.len();
            }
            if ui.button("Mirror X").clicked() {
                for v in &mut self.points {
                    v.x = -v.x;
                }
            }
            if ui.button("Rotate 90°").clicked() {
                for v in &mut self.points {
                    *v = geometry::rotate(*v, 90, false);
                }
            }
            if ui.button("Fit").clicked() {
                self.extent = extent(&self.points);
            }
        });
        let mut done = r.secondary_clicked()
            || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.fields.problem().is_none(),
                    egui::Button::new("Apply Shape"),
                )
                .clicked()
            {
                match custom_land::replace(fp, index, &self.points) {
                    Ok(()) => done = true,
                    Err(e) => self.error = e.to_string(),
                }
            }
            done |= ui.button("Cancel").clicked();
            if !self.error.is_empty() {
                ui.colored_label(Color32::ORANGE, &self.error);
            }
        });
        done
    }
}

pub(super) fn process_controls(ui: &mut egui::Ui, p: &mut FootprintPad, edits: &mut Edits) {
    let mut process = p.process.unwrap_or(PadProcess {
        mask: Aperture::Land,
        paste: Aperture::Land,
    });
    for (name, a, v) in [
        ("Solder Mask", &mut process.mask, &mut p.mask_expansion),
        ("Paste Mask", &mut process.paste, &mut p.paste_expansion),
    ] {
        ui.push_id(name, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(name);
                let mut open = *a != Aperture::Closed;
                if ui.checkbox(&mut open, "Calculated").changed() {
                    *a = if open {
                        Aperture::Land
                    } else {
                        Aperture::Closed
                    };
                }
                if open {
                    if ui.selectable_label(v.is_none(), "Rule").clicked() {
                        *v = None;
                        edits.invalid.remove(&(p.id, name));
                    }
                    if ui.selectable_label(v.is_some(), "Manual").clicked() {
                        v.get_or_insert(0);
                    }
                    if let Some(n) = v {
                        let mut x = length(*n);
                        if edits.value(ui, p.id, name, &mut x, false).changed() {
                            *n = mm(x);
                        }
                    }
                } else {
                    ui.label("Closed");
                }
            })
        });
    }
    p.process =
        (process.mask != Aperture::Land || process.paste != Aperture::Land).then_some(process);
}

pub(crate) use custom_land::rectangle;
pub(crate) fn update_mask(
    edits: &mut Edits,
    r: &mut eda_model::schematic::SymbolStroke,
    [a, b]: [Point; 2],
) {
    if a.x == b.x || a.y == b.y {
        edits.mask_corners.insert(r.id, [a, b]);
    } else {
        edits.mask_corners.remove(&r.id);
        custom_land::set_rectangle(r, a, b);
    }
}

pub(crate) fn masks(
    ui: &mut egui::Ui,
    fp: &mut Footprint,
    selected: &mut Option<Id>,
    edits: &mut Edits,
) {
    let mut remove = None;
    let mut copy = None;
    for (i, r) in fp
        .mask_artwork
        .iter_mut()
        .enumerate()
        .filter(|(_, r)| rectangle(r))
    {
        ui.push_id(r.id, |ui| {
            if ui
                .selectable_label(
                    *selected == Some(r.id),
                    format!(
                        "Top Solder Mask · Independent rectangle {} · {}",
                        i + 1,
                        fp.name
                    ),
                )
                .clicked()
            {
                *selected = if *selected == Some(r.id) {
                    None
                } else {
                    Some(r.id)
                };
            }
            if *selected != Some(r.id) {
                return;
            }
            let [mut a, mut b] = edits
                .mask_corners
                .get(&r.id)
                .copied()
                .unwrap_or([r.vertices[0], r.vertices[2]]);
            let old = (a, b);
            ui.horizontal_wrapped(|ui| {
                let inputs = [
                    edits.field(ui, r.id, "X1", &mut a.x),
                    edits.field(ui, r.id, "Y1", &mut a.y),
                    edits.field(ui, r.id, "X2", &mut b.x),
                    edits.field(ui, r.id, "Y2", &mut b.y),
                ];
                if (a.x == b.x || a.y == b.y)
                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    && let Some(r) = inputs.iter().find(|r| r.changed())
                {
                    r.request_focus();
                }
                if ui.button("Rotate 90°").clicked() {
                    a = geometry::rotate(a, 90, false);
                    b = geometry::rotate(b, 90, false);
                }
                if ui.button("Mirror X").clicked() {
                    a.x = -a.x;
                    b.x = -b.x;
                }
                if ui
                    .add_enabled(
                        edits.problem().is_none() && a.x != b.x && a.y != b.y,
                        egui::Button::new("Copy"),
                    )
                    .clicked()
                {
                    let mut next = r.clone();
                    next.id = Id::new_v4();
                    for v in &mut next.vertices {
                        v.x += mm(0.5);
                    }
                    copy = Some(next);
                }
                if ui.button("Delete").clicked() {
                    remove = Some(i);
                    edits.discard(r.id);
                }
                if edits.problem() == Some(r.id) && ui.button("Discard invalid entries").clicked() {
                    edits.discard(r.id);
                }
            });
            if (a, b) != old {
                update_mask(edits, r, [a, b]);
            }
            if edits.mask_corners.contains_key(&r.id) {
                ui.colored_label(
                    Color32::ORANGE,
                    "Move opposite corners apart to open the mask.",
                );
            }
        });
    }
    if let Some(i) = remove {
        fp.mask_artwork.remove(i);
        *selected = None;
    }
    if let Some(r) = copy {
        *selected = Some(r.id);
        fp.mask_artwork.push(r);
    }
}

pub(crate) fn mask_color(selected: bool) -> Color32 {
    if selected { Color32::YELLOW } else { MASK }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_stack_and_actions_remain_visible_wide_and_narrow() {
        let mut fp = eda_engine::library::authoring::blank().footprint;
        let p = &mut fp.pads[0];
        p.custom = Some(eda_model::schematic::CustomClearance::Outline);
        p.layer_mask = 1;
        p.drill = 0;
        let mut m = eda_model::schematic::SymbolStroke {
            id: Id::new_v4(),
            ink: Default::default(),
            vertices: vec![],
            width: 0,
            filled: true,
        };
        custom_land::set_rectangle(&mut m, Point::new(-10, -10), Point::new(10, 10));
        fp.mask_artwork.push(m);
        let mut edit = ShapeEdit::new(&fp, &fp.pads[0]);
        let mut grid = 0.1;
        for width in [900., 330.] {
            let ctx = egui::Context::default();
            let mut frame = || {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            Pos2::ZERO,
                            Vec2::new(width, 620.),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        assert!(!edit.show(ui, &mut fp, 0, &mut grid));
                    },
                );
                out.textures_delta.clear();
                out.shapes
                    .into_iter()
                    .filter_map(|s| match s.shape {
                        egui::Shape::Text(t) if s.clip_rect.contains(t.pos) => {
                            Some((t.galley.text().to_owned(), t.pos))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            frame();
            let labels = frame();
            let find = |label: &str| {
                labels
                    .iter()
                    .find(|(text, _)| text.starts_with(label))
                    .unwrap_or_else(|| panic!("Missing {label} at {width} in {labels:?}"))
                    .1
            };
            for label in [
                "Top Layer",
                "Custom Shape",
                "Solder Mask",
                "Paste Mask",
                "Independent mask",
                "Snap grid",
                "Apply Shape",
                "Cancel",
            ] {
                find(label);
            }
            if width > 570. {
                assert!(find("Pad Stack").x + 180. < find("Edit Shape").x);
            } else {
                assert!(find("Pad Stack").y < find("Edit Shape").y);
            }
        }
    }
}
