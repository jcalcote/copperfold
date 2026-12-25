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
fn screen(v: &View, [x, y]: [f64; 2]) -> Pos2 {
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
