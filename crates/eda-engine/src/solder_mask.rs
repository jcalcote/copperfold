use crate::geometry::{Copper, P, Shape};
use eda_model::{Id, ProjectState, schematic::Aperture};
use std::collections::HashMap;

/// The fabrication and inspection views use the same aperture geometry.
pub fn openings(
    state: &ProjectState,
    shapes: &[Copper],
    layer: u64,
    expansion: i64,
) -> Vec<Copper> {
    let side = usize::from(layer == 2);
    let lands: HashMap<_, _> = state
        .pcb
        .pads
        .iter()
        .map(|p| (p.id, p.mask_expansion.unwrap_or(expansion)))
        .chain(
            state
                .pcb
                .vias
                .iter()
                .filter(|v| !v.tented[side])
                .map(|v| (v.id, expansion)),
        )
        .collect();
    let process = process_windows(state, false);
    offset_lands(shapes, layer, &process, |s| {
        lands.get(&s.object_id).copied()
    })
}

/// Stencil apertures belong to single-sided, undrilled surface-mount pads.
pub fn paste_openings(
    state: &ProjectState,
    shapes: &[Copper],
    layer: u64,
    expansion: i64,
) -> Vec<Copper> {
    variant_paste_openings(state, shapes, layer, expansion, None)
}
pub fn variant_paste_openings(
    state: &ProjectState,
    shapes: &[Copper],
    layer: u64,
    expansion: i64,
    variant: Option<&eda_model::project::AssemblyVariant>,
) -> Vec<Copper> {
    let omitted: std::collections::HashSet<_> = variant
        .filter(|v| v.vary_paste)
        .into_iter()
        .flat_map(|v| {
            state
                .pcb
                .components
                .iter()
                .filter(move |c| {
                    v.parts
                        .get(&c.source_component_id)
                        .is_some_and(|p| p.not_fitted)
                })
                .map(|c| c.id)
        })
        .collect();
    let pads: HashMap<_, _> = state
        .pcb
        .pads
        .iter()
        .filter(|p| !omitted.contains(&p.component_id))
        .map(|p| (p.id, p.paste_expansion.unwrap_or(expansion)))
        .collect();
    let process = process_windows(state, true);
    offset_lands(shapes, layer, &process, |s| {
        if s.layers == layer && s.drill.is_none() {
            pads.get(&s.object_id).copied()
        } else {
            None
        }
    })
}

// A drawn process opening belongs to the footprint, independent of board-rule expansion.
fn process_windows(state: &ProjectState, paste: bool) -> HashMap<Id, (Aperture, bool)> {
    let models: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .filter_map(|p| {
            p.process
                .map(|proc| (p.id, if paste { proc.paste } else { proc.mask }))
        })
        .collect();
    if models.is_empty() {
        return HashMap::new();
    }
    let rotated: HashMap<_, _> = state
        .pcb
        .components
        .iter()
        .map(|c| (c.id, matches!(c.rotation, 90 | 270)))
        .collect();
    state
        .pcb
        .pads
        .iter()
        .filter_map(|p| {
            Some((
                p.id,
                (
                    *models.get(&p.footprint_pad_id)?,
                    *rotated.get(&p.component_id)?,
                ),
            ))
        })
        .collect()
}

fn offset_lands(
    shapes: &[Copper],
    layer: u64,
    process: &HashMap<Id, (Aperture, bool)>,
    expansion: impl Fn(&Copper) -> Option<i64>,
) -> Vec<Copper> {
    shapes
        .iter()
        .filter(|s| s.layers & layer != 0)
        .filter_map(|s| {
            let amount = expansion(s)?;
            let shape = match process.get(&s.object_id).copied() {
                Some((Aperture::Closed, _)) => return None,
                Some((
                    Aperture::Window {
                        width,
                        height,
                        radius,
                    },
                    rotated,
                )) => {
                    let (w, h) = if rotated {
                        (height, width)
                    } else {
                        (width, height)
                    };
                    let c = s.shape.center();
                    let (x, y) = (c.x as f64, c.y as f64);
                    let a = P {
                        x: x - w as f64 / 2.,
                        y: y - h as f64 / 2.,
                    };
                    let b = P {
                        x: x + w as f64 / 2.,
                        y: y + h as f64 / 2.,
                    };
                    if radius > 0 {
                        Shape::RoundedRect(a, b, radius as f64)
                    } else {
                        Shape::Rect(a, b)
                    }
                }
                _ => offset(s.shape, amount as f64)?,
            };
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
