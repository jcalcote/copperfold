use eda_model::{
    Point,
    schematic::{ScriptPosition, SymbolStroke},
};
use eframe::egui::{self, Pos2, Stroke};

#[derive(Default)]
struct Triangulator;

impl egui::cache::ComputerMut<&[Point], Vec<usize>> for Triangulator {
    fn compute(&mut self, points: &[Point]) -> Vec<usize> {
        eda_engine::library::concave_fill_indices(points).unwrap_or_default()
    }
}

pub(super) fn draw_stroke(
    painter: &egui::Painter,
    graphic: &SymbolStroke,
    points: Vec<Pos2>,
    stroke: Stroke,
) {
    draw_with_fill(painter, graphic, points, stroke, stroke.color);
}

fn draw_with_fill(
    painter: &egui::Painter,
    graphic: &SymbolStroke,
    points: Vec<Pos2>,
    stroke: Stroke,
    fill: egui::Color32,
) {
    if !graphic.filled {
        painter.add(egui::Shape::line(points, stroke));
    } else if eda_model::schematic::has_reflex_vertex(&graphic.vertices[..points.len()]) {
        let mut mesh = egui::Mesh::default();
        for &p in &points {
            mesh.colored_vertex(p, fill);
        }
        painter.ctx().memory_mut(|memory| {
            type Cache = egui::cache::FrameCache<Vec<usize>, Triangulator>;
            let indices = memory
                .caches
                .cache::<Cache>()
                .get(&graphic.vertices[..points.len()]);
            mesh.indices.extend(indices.iter().map(|&i| i as u32));
        });
        painter.add(egui::Shape::mesh(mesh));
        painter.add(egui::Shape::closed_line(points, stroke));
    } else {
        painter.add(egui::Shape::convex_polygon(points, fill, stroke));
    }
}

pub(super) fn draw_symbol_text(
    painter: &egui::Painter,
    text: &eda_model::schematic::SymbolText,
    at: egui::Pos2,
    height: f32,
    orientation: (u16, bool),
    color: egui::Color32,
) {
    paint_text(painter, text, at, height, Some(orientation), color);
}

pub(super) fn draw_sheet_text(
    painter: &egui::Painter,
    text: &eda_model::schematic::SymbolText,
    at: egui::Pos2,
    height: f32,
    color: egui::Color32,
) -> egui::Rect {
    paint_text(painter, text, at, height, None, color)
}

pub(super) fn paint_text(
    painter: &egui::Painter,
    text: &eda_model::schematic::SymbolText,
    at: egui::Pos2,
    height: f32,
    orientation: Option<(u16, bool)>,
    color: egui::Color32,
) -> egui::Rect {
    use eda_model::schematic::TextAnchor;
    let align = |anchor, reverse| match (anchor, reverse) {
        (TextAnchor::Start, false) | (TextAnchor::End, true) => egui::Align::Min,
        (TextAnchor::End, false) | (TextAnchor::Start, true) => egui::Align::Max,
        (TextAnchor::Center, _) => egui::Align::Center,
    };
    let (rotation, mirrored) = orientation.unwrap_or_default();
    let local = i32::from(text.rotation);
    let angle = (i32::from(rotation) + if mirrored { -local } else { local }).rem_euclid(360);
    let flip = orientation.is_some() && (angle == 90 || angle == 180);
    let anchor = egui::Align2([
        align(text.horizontal, mirrored ^ flip),
        align(text.vertical, flip),
    ]);
    let angle = if orientation.is_none() {
        (angle as f32).to_radians()
    } else if angle % 180 == 0 {
        0.
    } else {
        -std::f32::consts::FRAC_PI_2
    };
    if height < 1.0 || text.value.is_empty() || !text.valid() {
        return egui::Rect::NOTHING;
    }
    let height = height.min(256.);
    let mut job = egui::text::LayoutJob::default();
    let format = |script| egui::TextFormat {
        color,
        italics: text.italic,
        font_id: egui::FontId::proportional(if script == ScriptPosition::Baseline {
            height
        } else {
            0.70 * height
        }),
        valign: match script {
            ScriptPosition::Superscript => egui::Align::TOP,
            _ => egui::Align::BOTTOM,
        },
        ..Default::default()
    };
    let mut offset = 0;
    for span in &text.spans {
        if offset < span.range.start {
            job.append(
                &text.value[offset..span.range.start],
                0.,
                format(ScriptPosition::Baseline),
            );
        }
        job.append(&text.value[span.range.clone()], 0., format(span.script));
        offset = span.range.end;
    }
    if offset < text.value.len() {
        job.append(&text.value[offset..], 0., format(ScriptPosition::Baseline));
    }
    let galley = painter.layout_job(job);
    let origin = anchor.anchor_size(at, galley.size()).min;
    let shape =
        egui::epaint::TextShape::new(origin, galley, color).with_angle_and_anchor(angle, anchor);
    let rotation = egui::emath::Rot2::from_angle(angle);
    if text.spans.iter().any(|span| span.overbar) {
        let mut bars = text.spans.iter().filter(|s| s.overbar).peekable();
        let mut byte = 0;
        for row in &shape.galley.rows {
            for glyph in &row.glyphs {
                while bars.peek().is_some_and(|s| s.range.end <= byte) {
                    bars.next();
                }
                if bars.peek().is_some_and(|s| s.range.contains(&byte)) {
                    let start = row.pos.to_vec2() + glyph.logical_rect().left_top().to_vec2();
                    let end = start + egui::vec2(glyph.advance_width, 0.);
                    painter.line_segment(
                        [shape.pos + rotation * start, shape.pos + rotation * end],
                        Stroke::new((height * 0.065).max(0.7), color),
                    );
                }
                byte += glyph.chr.len_utf8();
            }
            byte += usize::from(row.ends_with_newline);
        }
    }
    // The bundled proportional face has one weight. Thicken the same glyphs
    // in text-local coordinates, retaining their metrics and anchor.
    if text.bold {
        let mut weight = shape.clone();
        weight.pos += rotation * egui::vec2(height * 0.045, 0.);
        painter.add(weight);
    }
    let bounds = egui::Rect::from_points(&[shape.pos, shape.pos + rotation * shape.galley.size()]);
    painter.add(shape);
    bounds
}

/// Paint opaque symbol backgrounds before their internal strokes and pin leads.
pub(super) fn artwork(
    p: &egui::Painter,
    s: &eda_model::Symbol,
    screen: impl Fn(Point) -> Pos2,
    scale: f32,
    ink: &super::palette::Ink,
) {
    if s.artwork.iter().any(|g| g.ink.frame_fill)
        && let Some(frame) = eda_engine::appearance::body_frame(s)
        && s.artwork[frame.sides[0]].ink.frame_fill
    {
        let g = frame.graphic(s);
        let (_, fill) = ink.graphic(&g, false);
        draw_with_fill(
            p,
            &g,
            frame.corners.into_iter().map(&screen).collect(),
            Stroke::NONE,
            fill,
        );
    }
    for g in eda_engine::appearance::paint_order(s) {
        let pin = matches!(g.vertices.as_slice(),[start,_] if s.pins.iter().any(|x|!x.hidden && x.position==*start));
        let (line, fill) = ink.graphic(g, pin);
        let width = if g.filled && g.width == 0 {
            0.
        } else {
            (g.width as f32 * scale).max(0.8)
        };
        // Some library rectangles collapse to one point. Do not feed
        // zero-length edges to the line tessellator (undefined normals).
        if !g.filled {
            let mut path: Vec<_> = g.vertices.iter().map(|p| screen(*p)).collect();
            path.dedup();
            if path.len() >= 2 {
                p.add(egui::Shape::line(path.clone(), Stroke::new(width, line)));
            }
            // Round caps and joins include coincident endpoints and reversals.
            for point in path {
                p.circle_filled(point, width * 0.5, line);
            }
            continue;
        }
        let count = g.vertices.len()
            - usize::from(!g.vertices.is_empty() && g.vertices.first() == g.vertices.last());
        draw_with_fill(
            p,
            g,
            g.vertices[..count].iter().copied().map(&screen).collect(),
            Stroke::new(width, line),
            fill,
        );
    }
}
