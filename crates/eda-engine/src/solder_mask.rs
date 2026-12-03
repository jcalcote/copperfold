use crate::geometry::{Copper, P, Shape};
use eda_model::ProjectState;
use std::collections::HashSet;

/// The fabrication and inspection views use the same aperture geometry.
pub fn openings(
    state: &ProjectState,
    shapes: &[Copper],
    layer: u64,
    expansion: i64,
) -> Vec<Copper> {
    let lands: HashSet<_> = state
        .pcb
        .pads
        .iter()
        .map(|p| p.id)
        .chain(state.pcb.vias.iter().map(|v| v.id))
        .collect();
    offset_lands(shapes, layer, expansion, |s| lands.contains(&s.object_id))
}

/// Stencil apertures belong to single-sided, undrilled surface-mount pads.
pub fn paste_openings(
    state: &ProjectState,
    shapes: &[Copper],
    layer: u64,
    expansion: i64,
) -> Vec<Copper> {
    let pads: HashSet<_> = state.pcb.pads.iter().map(|p| p.id).collect();
    offset_lands(shapes, layer, expansion, |s| {
        s.layers == layer && s.drill.is_none() && pads.contains(&s.object_id)
    })
}

fn offset_lands(
    shapes: &[Copper],
    layer: u64,
    expansion: i64,
    include: impl Fn(&Copper) -> bool,
) -> Vec<Copper> {
    shapes
        .iter()
        .filter(|s| s.layers & layer != 0 && include(s))
        .filter_map(|s| {
            let shape = offset(s.shape, expansion as f64)?;
            Some(Copper {
                shape,
                layers: layer,
                ..*s
            })
        })
        .collect()
}

fn offset(shape: Shape, amount: f64) -> Option<Shape> {
    match shape {
        Shape::Circle(at, r) => (r + amount > 0.).then_some(Shape::Circle(at, r + amount)),
        Shape::Rect(a, b) | Shape::RoundedRect(a, b, _) => {
            let lo = P {
                x: a.x - amount,
                y: a.y - amount,
            };
            let hi = P {
                x: b.x + amount,
                y: b.y + amount,
            };
            if lo.x >= hi.x || lo.y >= hi.y {
                return None;
            }
            if let Shape::RoundedRect(_, _, r) = shape
                && r + amount > 0.
            {
                Some(Shape::RoundedRect(lo, hi, r + amount))
            } else {
                Some(Shape::Rect(lo, hi))
            }
        }
        Shape::Capsule(..) => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contracts_changes_corner_radius_and_suppresses_closed_openings() {
        let land = Shape::RoundedRect(P { x: 0., y: 0. }, P { x: 100., y: 60. }, 10.);
        assert!(
            matches!(offset(land,5.),Some(Shape::RoundedRect(a,b,15.)) if a.x== -5. && b.y==65.)
        );
        assert!(matches!(offset(land,-15.),Some(Shape::Rect(a,b)) if a.x==15. && b.y==45.));
        assert!(offset(land, -30.).is_none());
        assert!(offset(Shape::Circle(P { x: 0., y: 0. }, 4.), -5.).is_none());
    }
}
