//! Net label justification in design millimetres, before page or camera transforms.
use super::*;
use eda_model::schematic::NetLabel;

type Bounds = [XY; 2];
fn bounds(a: XY, b: XY) -> Bounds {
    [
        [a[0].min(b[0]), a[1].min(b[1])],
        [a[0].max(b[0]), a[1].max(b[1])],
    ]
}
fn overlaps(a: Bounds, b: Bounds, margin: f64) -> bool {
    (0..2).all(|i| a[0][i] < b[1][i] + margin && a[1][i] + margin > b[0][i])
}

/// Keep one accumulator per sheet and visit labels in source order. This
/// avoids depending on the raster font, view clipping or the output subset.
#[derive(Default)]
pub struct LabelLayout {
    placed: Vec<Bounds>,
}

pub struct LabelPlacement {
    pub right: bool,
    pub gap: f64,
    pub width: f64,
    pub height: f64,
}

impl LabelLayout {
    pub fn place(&mut self, state: &ProjectState, label: &NetLabel, text: &str) -> LabelPlacement {
        let sheet = label.sheet_id;
        let style = label.style;
        let height = f64::from(style.height_um.unwrap_or(2000)) / 1000.;
        let width = text.chars().map(schematic::advance).sum::<f64>() * height;
        let gap = if crate::bus::indexed(&label.name) {
            state
                .schematic
                .sheets
                .iter()
                .filter(|s| s.id == sheet)
                .flat_map(|s| &s.buses)
                .filter(|b| !b.entry && crate::bus::hit(b, label.position))
                .map(|b| f64::from(b.width_um) / 2000.)
                .fold(0., f64::max)
        } else {
            0.
        };
        let [x, y] = xy(label.position);
        let world = |u: f64, v: f64| match style.rotation {
            90 => [x - v, y + u],
            180 => [x - u, y - v],
            270 => [x + v, y - u],
            _ => [x + u, y + v],
        };
        let rect = |right| {
            let u = if right { -width } else { 0. };
            let v = if style.below { gap } else { -height - gap };
            bounds(world(u, v), world(u + width, v + height))
        };
        let cost = |r| {
            let mut cost = 3 * self.placed.iter().filter(|o| overlaps(r, **o, 0.)).count();
            for w in state.schematic.wires.iter().filter(|w| w.sheet_id == sheet) {
                for segment in w.vertices.windows(2) {
                    if overlaps(r, bounds(xy(segment[0]), xy(segment[1])), -0.12) {
                        cost += 2;
                    }
                }
            }
            for c in state
                .schematic
                .components
                .iter()
                .filter(|c| c.sheet_id == sheet)
            {
                if let Some(symbol) = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id) {
                    let corners = crate::alignment::symbol_body_corners(symbol);
                    let at = |p| xy(crate::connectivity::pin_position(c, p));
                    if overlaps(r, bounds(at(corners[0]), at(corners[2])), 0.13) {
                        cost += 5;
                    }
                }
            }
            cost
        };
        let right = style
            .right
            .unwrap_or_else(|| cost(rect(true)) < cost(rect(false)));
        self.placed.push(rect(right));
        LabelPlacement {
            right,
            gap,
            width,
            height,
        }
    }
}
