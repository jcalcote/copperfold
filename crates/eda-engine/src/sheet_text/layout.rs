//! Shared millimetre layout for the desktop, hit testing and publishing.
use super::*;
use eda_model::{
    Point,
    schematic::{DrawingKind, ScriptPosition, SheetGraphic, TextAnchor, TextFrame},
};

const MM: f64 = 0.00000254;
type XY = [f64; 2];
fn xy(p: Point) -> XY {
    [p.x as f64 * MM, p.y as f64 * MM]
}
fn shift(a: Point, b: Point) -> Point {
    Point::new(a.x + b.x, a.y + b.y)
}
fn bounds(a: Point, b: Point) -> [Point; 2] {
    [
        Point::new(a.x.min(b.x), a.y.min(b.y)),
        Point::new(a.x.max(b.x), a.y.max(b.y)),
    ]
}

#[derive(Default)]
pub struct Layout {
    pub figures: Vec<SheetGraphic>,
    pub runs: Vec<Run>,
}
pub struct Run {
    pub text: String,
    pub at: XY,
    pub clip: Option<[XY; 2]>,
    pub angle: u16,
    pub height: f64,
    pub stretch: f64,
    pub width: f64,
    pub weight: f64,
    pub color: Option<[u8; 3]>,
    pub alpha: u8,
    pub italic: bool,
    pub bar: bool,
}

fn cell_rect(frame: &TextFrame, t: &SymbolText) -> [Point; 2] {
    let a = t.position;
    bounds(frame.map(a), frame.map(shift(a, t.frame().unwrap().size())))
}

pub fn hit_cell(t: &SymbolText, local: Point) -> Option<usize> {
    let f = t.frame()?;
    t.table()?.cells.iter().position(|c| {
        if c.span == [0, 0] {
            return false;
        }
        let [a, b] = cell_rect(f, &c.text);
        (a.x..=b.x).contains(&local.x) && (a.y..=b.y).contains(&local.y)
    })
}

pub fn layout(t: &SymbolText, vars: &TextVariables) -> Layout {
    let mut layout = Layout::default();
    if !t.valid() || t.sheet.as_ref().is_none_or(|d| d.hidden) {
        return layout;
    }
    let display = evaluate(t, vars);
    if let (Some(table), Some(f)) = (t.table(), t.frame()) {
        let owners = table.owners().unwrap();
        let w = table.columns.len();
        let xs = TextTable::offsets(&table.columns);
        let ys = TextTable::offsets(&table.rows);
        for (i, c) in table.cells.iter().enumerate() {
            if owners[i] == i {
                let rect = cell_rect(f, &c.text).map(|p| shift(p, t.position));
                layout.content(&c.text, &display.values[i], rect);
            }
        }
        let map = |p| shift(t.position, f.map(p));
        if table.external {
            let mut outline = f.outline.clone();
            outline.start = t.position;
            outline.end = shift(t.position, f.size());
            layout.figures.push(outline);
        }
        for horizontal in [true, false] {
            let (axis, cross) = if horizontal { (&ys, &xs) } else { (&xs, &ys) };
            for i in 1..axis.len() - 1 {
                let g = if horizontal && i == 1 && table.header {
                    &f.outline
                } else if if horizontal {
                    table.horizontal
                } else {
                    table.vertical
                } {
                    &table.separators
                } else {
                    continue;
                };
                if !g.style.border {
                    continue;
                }
                let point = |j: usize| {
                    map(if horizontal {
                        Point::new(cross[j], axis[i])
                    } else {
                        Point::new(axis[i], cross[j])
                    })
                };
                // Continuous runs preserve dash phase across unmerged cells.
                let mut start = None;
                for j in 0..cross.len() {
                    let draw = j + 1 < cross.len()
                        && if horizontal {
                            owners[i * w + j] != owners[(i - 1) * w + j]
                        } else {
                            owners[j * w + i] != owners[j * w + i - 1]
                        };
                    if draw {
                        start.get_or_insert(j);
                    } else if let Some(a) = start.take() {
                        let mut line = g.clone();
                        line.kind = DrawingKind::Line;
                        line.style.fill = None;
                        line.start = point(a);
                        line.end = point(j);
                        layout.figures.push(line)
                    }
                }
            }
        }
    } else {
        let end = t
            .frame()
            .map_or(t.position, |f| shift(t.position, f.size()));
        layout.content(t, &display.values[0], [t.position, end]);
    }
    layout
}

#[derive(Clone, Copy)]
struct Glyph {
    c: char,
    width: f64,
    script: ScriptPosition,
    bar: bool,
}
fn scale(script: ScriptPosition) -> f64 {
    if script == ScriptPosition::Baseline {
        1.
    } else {
        0.7
    }
}
fn wrap(glyphs: &[Glyph], limit: f64) -> Vec<&[Glyph]> {
    let mut lines = vec![];
    for mut line in glyphs.split(|g| g.c == '\n') {
        loop {
            let mut width = 0.;
            let mut space = 0;
            let mut split = None;
            for (i, g) in line.iter().enumerate() {
                if g.c == ' ' {
                    space = i;
                }
                width += g.width;
                if width > limit && i > 0 {
                    split = Some(if space > 0 { space } else { i });
                    break;
                }
            }
            if let Some(i) = split {
                lines.push(&line[..i]);
                line = &line[i + usize::from(line[i].c == ' ')..];
                if line.is_empty() {
                    break;
                }
            } else {
                lines.push(line);
                break;
            }
        }
    }
    lines
}
fn align(a: TextAnchor) -> f64 {
    match a {
        TextAnchor::Start => 0.,
        TextAnchor::Center => 0.5,
        TextAnchor::End => 1.,
    }
}
impl Layout {
    fn content(&mut self, t: &SymbolText, value: &str, [start, end]: [Point; 2]) {
        let d = t.sheet.as_ref().unwrap();
        let [mut x, mut y] = xy(start);
        let h = t.height as f64 * MM;
        let stretch = d.width.unwrap_or(t.height) as f64 / t.height as f64
            * if d.face.is_some() { 1. } else { 1.19 };
        let vertical = !t.rotation.is_multiple_of(180);
        let ax = align(t.horizontal);
        let ay = align(t.vertical);
        let mut limit = f64::INFINITY;
        let mut clip = None;
        if let Some(f) = &d.frame {
            let mut g = f.outline.clone();
            g.start = start;
            g.end = end;
            if g.style.border || g.style.fill.is_some() {
                self.figures.push(g)
            }
            let [u, v] = xy(end);
            let [l, a, r, b] = f.margins.map(|n| n as f64 * MM);
            let (left, top, right, bottom) = (x + l, y + a, u - r, v - b);
            if f.wrap {
                limit = if vertical { bottom - top } else { right - left };
            }
            if f.wrap && !f.spill_vertical || !f.wrap && f.clip {
                if right <= left || bottom <= top {
                    return;
                }
                clip = Some([[left, top], [right, bottom]]);
            }
            let anchor = |lo: f64, hi: f64, mid: f64, k: f64| {
                if k == 0.5 && d.kicad {
                    mid
                } else {
                    lo + (hi - lo) * k
                }
            };
            let mid = [(x + u) / 2., (y + v) / 2.];
            if vertical {
                x = anchor(left, right, mid[0], ay);
                y = anchor(bottom, top, mid[1], ax);
            } else {
                x = anchor(left, right, mid[0], ax);
                y = anchor(top, bottom, mid[1], ay);
            }
        } else if d.kicad {
            y -= 0.25;
        }
        if d.hidden || value.is_empty() {
            return;
        }
        let (raw, spans) = if d.kicad {
            crate::library::kicad::annotation_spans(value)
                .unwrap_or_else(|_| (value.to_owned(), vec![]))
        } else {
            (value.to_owned(), t.spans.clone())
        };
        let mut spans = spans.iter().peekable();
        let mut glyphs = vec![];
        for (i, c) in raw.char_indices() {
            if c == '\r' {
                continue;
            }
            while spans.peek().is_some_and(|s| s.range.end <= i) {
                spans.next();
            }
            let (script, bar) = spans
                .peek()
                .filter(|s| s.range.contains(&i))
                .map_or((ScriptPosition::Baseline, false), |s| (s.script, s.overbar));
            let width = crate::publishing::advance(c) * h * 1.44 * stretch * scale(script);
            glyphs.push(Glyph {
                c,
                width,
                script,
                bar,
            });
        }
        let lines = wrap(&glyphs, limit);
        let angle = f64::from(t.rotation).to_radians();
        let (sin, cos) = angle.sin_cos();
        let pitch = h * 1.61;
        let y0 = h - ay * (h + (lines.len() - 1) as f64 * pitch);
        for (index, line) in lines.into_iter().enumerate() {
            let mut dx = -ax * line.iter().map(|g| g.width).sum::<f64>();
            for group in line.chunk_by(|a, b| a.script == b.script && a.bar == b.bar) {
                let first = group[0];
                let dy = y0
                    + index as f64 * pitch
                    + h * match first.script {
                        ScriptPosition::Baseline => 0.,
                        ScriptPosition::Subscript => 0.23,
                        ScriptPosition::Superscript => -0.45,
                    };
                let width = group.iter().map(|g| g.width).sum();
                let weight = if d.thickness != 0 {
                    (d.thickness as f64 * MM - h * 0.064).max(0.)
                } else if t.bold {
                    h * 0.1
                } else if d.kicad {
                    h * 0.04
                } else {
                    0.
                };
                self.runs.push(Run {
                    text: group.iter().map(|g| g.c).collect(),
                    at: [x + dx * cos - dy * sin, y + dx * sin + dy * cos],
                    clip,
                    angle: t.rotation,
                    height: h * scale(first.script),
                    stretch,
                    width,
                    weight,
                    color: d.color.or(d.kicad.then_some([0, 0, 194])),
                    alpha: d.alpha,
                    italic: t.italic,
                    bar: first.bar,
                });
                dx += width;
            }
        }
    }
}
