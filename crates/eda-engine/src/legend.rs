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
    match character.to_ascii_uppercase() {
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
    use eda_model::primitive::Face;
    let face = if bottom {
        Face::BottomOverlay
    } else {
        Face::TopOverlay
    };
    for o in state
        .pcb
        .board
        .primitives
        .iter()
        .filter(|o| o.face == face && o.stroke())
    {
        for w in o.path().windows(2) {
            items.push(LegendStroke {
                owner: o.id,
                text: false,
                width: o.width as f64,
                from: w[0].into(),
                to: w[1].into(),
            });
        }
    }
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

fn turn(x: f64, y: f64, rotation: u16) -> (f64, f64) {
    match rotation {
        90 => (-y, x),
        180 => (-x, -y),
        270 => (y, -x),
        _ => (x, y),
    }
}

/// Represent existing plotted text in footprint-local coordinates before its first edit.
pub fn editable_style(component: &eda_model::BoardComponent) -> eda_model::pcb::DesignatorStyle {
    component.legend.unwrap_or_else(|| {
        let mut style = eda_model::pcb::DesignatorStyle::default();
        let inverse = (360 - component.rotation % 360) % 360;
        if component.bottom {
            style.offset.x = -style.offset.x;
        }
        style.offset = crate::geometry::rotate(style.offset, inverse, false);
        if component.bottom {
            style.offset.x = -style.offset.x;
        }
        style.rotation = if component.bottom {
            component.rotation % 360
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
    let world = |x, y| {
        let (mut x, y, rotation) = if let Some(style) = component.legend {
            let (x, y) = turn(x, y, style.rotation);
            (
                x + style.offset.x as f64,
                y + style.offset.y as f64,
                component.rotation,
            )
        } else {
            (x + 2. * unit, y + 2. * unit, 0)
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
