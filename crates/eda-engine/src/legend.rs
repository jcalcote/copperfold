pub mod lettering;
pub mod marks;
use crate::geometry::P;
use eda_model::{Id, ProjectState};

pub struct LegendStroke {
    pub owner: Id,
    pub text: bool,
    pub width: f64,
    pub from: P,
    pub to: P,
}
pub(crate) fn glyph(character: char) -> [u8; 7] {
    fixed_glyph(character.to_ascii_uppercase())
}

pub(crate) fn fixed_glyph(character: char) -> [u8; 7] {
    match character {
        'a' => [0, 0, 14, 1, 15, 17, 15],
        'b' => [16, 16, 30, 17, 17, 17, 30],
        'c' => [0, 0, 15, 16, 16, 16, 15],
        'd' => [1, 1, 15, 17, 17, 17, 15],
        'e' => [0, 0, 14, 17, 31, 16, 14],
        'f' => [6, 9, 8, 28, 8, 8, 8],
        'g' => [0, 15, 17, 17, 15, 1, 14],
        'h' => [16, 16, 30, 17, 17, 17, 17],
        'i' => [4, 0, 12, 4, 4, 4, 14],
        'j' => [2, 0, 6, 2, 2, 18, 12],
        'k' => [16, 16, 18, 20, 24, 20, 18],
        'l' => [12, 4, 4, 4, 4, 4, 14],
        'm' => [0, 0, 26, 21, 21, 21, 21],
        'n' => [0, 0, 30, 17, 17, 17, 17],
        'o' => [0, 0, 14, 17, 17, 17, 14],
        'p' => [0, 30, 17, 17, 30, 16, 16],
        'q' => [0, 15, 17, 17, 15, 1, 1],
        'r' => [0, 0, 22, 25, 16, 16, 16],
        's' => [0, 0, 15, 16, 14, 1, 30],
        't' => [0, 8, 28, 8, 8, 9, 6],
        'u' => [0, 0, 17, 17, 17, 19, 13],
        'v' => [0, 0, 17, 17, 17, 10, 4],
        'w' => [0, 0, 17, 17, 21, 21, 10],
        'x' => [0, 0, 17, 10, 4, 10, 17],
        'y' => [0, 17, 17, 17, 15, 1, 14],
        'z' => [0, 0, 31, 2, 4, 8, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 14],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 18, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        ' ' => [0; 7],
        '+' => [0, 4, 4, 31, 4, 4, 0],
        '/' => [1, 1, 2, 4, 8, 16, 16],
        '.' => [0, 0, 0, 0, 0, 6, 6],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '*' => [0, 4, 21, 14, 21, 4, 0],
        '_' => [0, 0, 0, 0, 0, 0, 31],
        _ => [14, 17, 1, 2, 4, 0, 4],
    }
}

pub fn strokes(state: &ProjectState, bottom: bool) -> Vec<LegendStroke> {
    let mut items = Vec::new();
    let face = if bottom {
        Face::BottomOverlay
    } else {
        Face::TopOverlay
    };
    items.extend(drawing(state, face));
    for line in state
        .pcb
        .board
        .legend
        .iter()
        .filter(|line| line.bottom == bottom)
    {
        for e in line.vertices.windows(2) {
            items.push(LegendStroke {
                owner: line.id,
                text: false,
                width: line.width as f64,
                from: e[0].into(),
                to: e[1].into(),
            });
        }
    }
    for component in &state.pcb.components {
        if let Some(fp) = state
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == component.footprint_id)
        {
            for line in fp
                .legend
                .iter()
                .filter(|l| (component.bottom ^ l.bottom) == bottom)
            {
                for edge in line.vertices.windows(2) {
                    let world = |p| {
                        let q = crate::geometry::rotate(p, component.rotation, component.bottom);
                        P {
                            x: (component.position.x + q.x) as f64,
                            y: (component.position.y + q.y) as f64,
                        }
                    };
                    items.push(LegendStroke {
                        owner: component.id,
                        text: false,
                        width: line.width as f64,
                        from: world(edge[0]),
                        to: world(edge[1]),
                    });
                }
            }
        }
        if component.bottom == bottom {
            items.extend(designator(component));
        }
    }
    items
}

fn turn(x: f64, y: f64, rotation: f64) -> (f64, f64) {
    match rotation {
        90. => (-y, x),
        180. => (-x, -y),
        270. => (y, -x),
        0. => (x, y),
        _ => {
            let (s, c) = rotation.to_radians().sin_cos();
            (x * c - y * s, x * s + y * c)
        }
    }
}

/// Represent existing plotted text in footprint-local coordinates before its first edit.
pub fn editable_style(component: &eda_model::BoardComponent) -> eda_model::pcb::DesignatorStyle {
    component.legend.unwrap_or_else(|| {
        let mut style = eda_model::pcb::DesignatorStyle::default();
        let inverse = -component.rotation;
        if component.bottom {
            style.offset.x = -style.offset.x;
        }
        style.offset = crate::geometry::rotate(style.offset, inverse, false);
        if component.bottom {
            style.offset.x = -style.offset.x;
        }
        style.rotation = if component.bottom {
            component.rotation
        } else {
            inverse
        };
        style
    })
}
pub fn designator(component: &eda_model::BoardComponent) -> Vec<LegendStroke> {
    let mut items = Vec::new();
    if component.legend.is_some_and(|s| !s.visible) {
        return items;
    }
    let unit = 50_000_000. / 127.;
    let (pixel, width) = component.legend.map_or((unit * 0.28, unit * 0.12), |s| {
        ((s.height - s.stroke) as f64 / 6., s.stroke as f64)
    });
    // Keep the source center, stroke and height while compressing the advance.
    let world = |x: f64, y| {
        let x = if component.condensed {
            let center = (component.designator.chars().count() as f64 * 6. - 1.) * pixel / 2.;
            center + (x - center) * 0.72
        } else {
            x
        };
        let (mut x, y, rotation) = if let Some(style) = component.legend {
            let (x, y) = turn(x, y, style.rotation.degrees());
            (
                x + style.offset.x as f64,
                y + style.offset.y as f64,
                component.rotation.degrees(),
            )
        } else {
            (x + 2. * unit, y + 2. * unit, 0.)
        };
        if component.bottom {
            x = -x;
        }
        let (dx, dy) = turn(x, y, rotation);
        P {
            x: component.position.x as f64 + dx,
            y: component.position.y as f64 + dy,
        }
    };
    for (index, character) in component.designator.chars().enumerate() {
        for (row, bits) in glyph(character).into_iter().enumerate() {
            for column in 0..5 {
                if bits & (1 << (4 - column)) == 0 {
                    continue;
                }
                let x = (index * 6 + column) as f64 * pixel;
                // Glyph rows start at the top. The PCB and fabrication files use Y-up.
                let y = (6 - row) as f64 * pixel;
                items.push(LegendStroke {
                    owner: component.id,
                    text: true,
                    width,
                    from: world(x, y),
                    to: world(x + pixel * 0.75, y),
                });
            }
        }
    }
    items
}

use eda_model::primitive::{Face, Kind, Primitive};
pub fn drawing(s: &ProjectState, face: Face) -> Vec<LegendStroke> {
    s.pcb
        .board
        .primitives
        .iter()
        .filter(|o| o.face == face && (o.annotation() || o.stroke()))
        .flat_map(marks)
        .collect()
}
/// One stroke list for the interactive preview, the physical overlay and the plots.
pub fn marks(o: &Primitive) -> Vec<LegendStroke> {
    if o.mark.is_some() {
        return crate::legend::marks::ink(o);
    }
    if o.caption.is_some() {
        return lettering::marks(o);
    }
    if matches!(o.face, Face::Drawing(_)) {
        return crate::drawings::marks(o);
    }
    let mut out = Vec::new();
    let mut line = |from: P, to: P| {
        out.push(LegendStroke {
            owner: o.id,
            text: o.annotation(),
            width: o.width as f64,
            from,
            to,
        })
    };
    if o.stroke() {
        for w in o.path().windows(2) {
            line(w[0].into(), w[1].into());
        }
        return out;
    }
    let Some(start) = o.points.first() else {
        return out;
    };
    let mut origin = P::from(*start);
    let pitch = (o.height - o.width) as f64 / 6.;
    let mut text = o.text.clone();
    if o.kind == Kind::Dimension {
        let Some(end) = o.points.get(1) else {
            return out;
        };
        let a = origin;
        let b = P::from(*end);
        let Some((u, v, len)) = o.measurement() else {
            return out;
        };
        let q = P::from(*o.points.get(2).unwrap_or(end));
        let shift = |p: P| {
            let offset = (q.y - p.y) * u - (q.x - p.x) * v;
            P {
                x: p.x - v * offset,
                y: p.y + u * offset,
            }
        };
        let (c, d) = (shift(a), shift(b));
        line(a, c);
        line(b, d);
        line(c, d);
        let arrow = (o.height as f64 * 0.85).min(len / 4.);
        for (at, k) in [(c, arrow), (d, -arrow)] {
            for side in [-0.34, 0.34] {
                line(
                    at,
                    P {
                        x: at.x + k * (u - side * v),
                        y: at.y + k * (v + side * u),
                    },
                );
            }
        }
        text = o.value().unwrap();
        origin = P {
            x: (c.x + d.x) / 2. - text.len() as f64 * 3. * pitch,
            y: (c.y + d.y) / 2. + 2. * pitch,
        };
        if v.abs() > u.abs() {
            origin.x = (c.x + d.x) / 2. + 2. * pitch;
        }
    }
    if let Some(p) = o.text_position {
        origin = p.into()
    }
    let horizontal = if o.text_width > 0 {
        (o.text_width - o.width) as f64 / (text.len() as f64 * 6. - 1.25)
    } else {
        pitch
    };
    let point = |x: f64, y: f64| {
        let (x, y) = turn(
            if o.mirror_x { -x } else { x },
            if o.mirror_y { -y } else { y },
            o.text_angle(),
        );
        P {
            x: origin.x + x,
            y: origin.y + y,
        }
    };
    for (i, ch) in text.chars().enumerate() {
        for (j, row) in glyph(ch).into_iter().enumerate() {
            for col in 0..5 {
                if row & (1 << (4 - col)) != 0 {
                    let x = (i * 6 + col) as f64 * horizontal;
                    let y = (6 - j) as f64 * pitch;
                    line(point(x, y), point(x + horizontal * 0.75, y));
                }
            }
        }
    }
    out
}

pub fn clipped(pcb: &eda_model::Pcb, p: &Primitive) -> bool {
    use crate::geometry::{Shape, board_distance};
    let outline = pcb
        .board
        .outline
        .iter()
        .copied()
        .map(Into::into)
        .collect::<Vec<_>>();
    !outline.is_empty()
        && marks(p)
            .into_iter()
            .any(|s| !board_distance(Shape::Capsule(s.from, s.to, s.width / 2.), &outline).0)
}
