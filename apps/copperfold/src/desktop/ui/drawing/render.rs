use super::*;
use egui::cache::{ComputerMut, FrameCache};

#[derive(Default)]
struct Tesselator;
type Triangles = std::sync::Arc<Vec<[[f64; 2]; 3]>>;
impl ComputerMut<&SheetGraphic, Option<Triangles>> for Tesselator {
    fn compute(&mut self, g: &SheetGraphic) -> Option<Triangles> {
        sheet_art::interior(&sheet_art::flatten(&sheet_art::region(g), 0.0002))
            .ok()
            .map(Into::into)
    }
}
pub(super) fn screen(v: &View, [x, y]: [f64; 2]) -> Pos2 {
    v.rect.center()
        + (Vec2::new(x as f32, y as f32) - v.camera.center)
            * Vec2::new(1., v.camera.vertical)
            * v.camera.scale
}
pub(super) fn outline(g: &SheetGraphic, v: &View) -> Vec<Pos2> {
    sheet_art::flatten(&sheet_art::path(g), 0.1 / v.camera.scale as f64)
        .into_iter()
        .map(|q| screen(v, q))
        .collect()
}
pub(super) fn region_bounds(points: &[Pos2], g: &SheetGraphic, v: &View) -> Rect {
    let mut bounds = Rect::from_points(points);
    if g.kind == Arc
        && g.style.fill.is_some()
        && let Some(s) = sweep(g)
    {
        bounds.extend_with(v.screen(s.center_point()));
    }
    bounds
}
fn tint([r, g, b]: [u8; 3], a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}
pub(super) fn paint(p: &egui::Painter, v: &View, g: &SheetGraphic) {
    let points = outline(g, v);
    let width = g.width_mm() as f32 * v.camera.scale;
    if !v
        .rect
        .intersects(region_bounds(&points, g, v).expand(width))
    {
        return;
    }
    if let Some(i) = &g.image {
        picture::paint(p, v, g, i);
    }
    if let Some(fill) = g.style.fill {
        if fill.style == FillStyle::Solid {
            let triangles = p.ctx().memory_mut(|m| {
                m.caches
                    .cache::<FrameCache<Option<Triangles>, Tesselator>>()
                    .get(g)
                    .clone()
            });
            if let Some(tris) = triangles {
                let mut mesh = egui::Mesh::default();
                let c = tint(fill.color, fill.alpha);
                for t in tris.iter() {
                    let i = mesh.vertices.len() as u32;
                    for &q in t {
                        mesh.colored_vertex(screen(v, q), c);
                    }
                    mesh.add_triangle(i, i + 1, i + 2);
                }
                if !mesh.vertices.is_empty() {
                    p.add(egui::Shape::mesh(mesh));
                }
            } else {
                p.text(
                    points[0],
                    egui::Align2::LEFT_BOTTOM,
                    "Check drawing fill",
                    egui::FontId::default(),
                    Color32::RED,
                );
            }
        } else {
            let c = tint(fill.color, (f32::from(fill.alpha) * 0.4).round() as u8);
            for segment in sheet_art::hatches(g, &sheet_art::flatten(&sheet_art::region(g), 0.001))
            {
                p.line_segment(
                    segment.map(|q| screen(v, q)),
                    Stroke::new((width / 2.).max(0.5), c),
                );
            }
        }
    }
    if !g.style.border {
        return;
    }
    let pen = Stroke::new(width.max(0.5), tint(g.color, g.style.alpha));
    let cycle = sheet_art::dash(g);
    if g.collapsed && points.iter().all(|q| *q == points[0]) {
        p.circle_filled(points[0], pen.width / 2., pen.color);
    } else if cycle.is_empty() || cycle.iter().sum::<f64>() * f64::from(v.camera.scale) < 1. {
        p.add(egui::Shape::line(points, pen));
    } else {
        let (dashes, gaps): (Vec<_>, Vec<_>) = cycle
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[d, h]| {
                (
                    (*d as f32 * v.camera.scale + width * 0.8),
                    (*h as f32 * v.camera.scale - width * 0.8).max(0.01),
                )
            })
            .unzip();
        p.extend(egui::Shape::dashed_line_with_offset(
            &points, pen, &dashes, &gaps, 0.,
        ));
    }
}

pub(in super::super) fn note(
    p: &egui::Painter,
    v: &View,
    s: &Sheet,
    t: &SymbolText,
    default: Color32,
    draw: bool,
) -> Rect {
    if t.sheet.is_none() {
        return crate::desktop::symbol_art::draw_sheet_text(
            p,
            t,
            v.screen(t.position),
            t.height as f32 / NATIVE_PER_MM * v.camera.scale,
            default,
        );
    }
    if t.sheet.as_ref().is_some_and(|d| d.hidden) {
        return Rect::NOTHING;
    }
    let mut bounds = Rect::NOTHING;
    if let Some(g) = frame_rect(t) {
        bounds = Rect::from_two_pos(v.screen(g.start), v.screen(g.end));
        if !draw {
            return bounds;
        }
    }
    let layout = eda_engine::sheet_text::layout::layout(t, eda_engine::sheet_text::variables(s));
    for g in layout.figures {
        paint(p, v, &g);
    }
    for run in layout.runs {
        let painter = if let Some([a, b]) = run.clip {
            p.with_clip_rect(Rect::from_two_pos(screen(v, a), screen(v, b)))
        } else {
            p.clone()
        };
        let scale = v.camera.scale;
        let angle = (run.angle as f32).to_radians();
        let rot = egui::emath::Rot2::from_angle(angle);
        let at = screen(v, run.at);
        let w = run.width as f32 * scale;
        let h = run.height as f32 * scale;
        let rect = Rect::from_two_pos(at, at + rot * Vec2::new(w, -h));
        if t.frame().is_none() {
            bounds = bounds.union(rect)
        }
        if !draw || h < 0.6 || !painter.clip_rect().intersects(rect.expand(h * 0.3)) {
            continue;
        }
        let color = run
            .color
            .map_or(default, rgb)
            .gamma_multiply(f32::from(run.alpha) / 255.);
        if run.bar {
            let a = at - rot * Vec2::Y * h * 1.18;
            painter.line_segment([a, a + rot * Vec2::X * w], Stroke::new(h * 0.085, color));
        }
        let mut text = sheet_text(&painter, &run.text, h * 1.44, color);
        let shape = std::sync::Arc::make_mut(&mut text.shape.galley);
        let xscale = w / shape.size().x.max(0.001);
        for row in &mut shape.rows {
            let row = std::sync::Arc::make_mut(&mut row.row);
            for vertex in &mut row.visuals.mesh.vertices {
                vertex.pos.x = vertex.pos.x * xscale
                    + if run.italic {
                        (h * 1.3 - vertex.pos.y) * 0.18
                    } else {
                        0.
                    };
            }
        }
        text.shape.pos = at - rot * Vec2::Y * h * 1.34;
        if run.weight > 0. {
            let mut extra = text.shape.clone();
            extra.pos += rot * Vec2::X * run.weight as f32 * scale;
            painter.add(extra.with_angle(angle));
        }
        painter.add(text.shape.with_angle(angle));
    }
    bounds
}
