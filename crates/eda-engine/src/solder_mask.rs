use crate::geometry::{Copper, P, Shape};
use eda_model::{Id, ProjectState, schematic::Aperture};
use std::collections::HashMap;

/// Resolve local pad faces after board-side placement. A missing map entry
/// means deliberately closed, while a missing value means inherit.
pub(crate) fn margins(state: &ProjectState, layer: u64, paste: bool) -> HashMap<Id, Option<i64>> {
    let parents: HashMap<_, _> = state
        .pcb
        .components
        .iter()
        .map(|c| (c.id, c.bottom))
        .collect();
    state
        .pcb
        .pads
        .iter()
        .filter_map(|p| {
            let i = usize::from(
                (layer == 2) ^ parents.get(&p.component_id).copied().unwrap_or_default(),
            );
            let value = match (&p.faces, paste) {
                (Some(f), true) if f.no_paste => return None,
                (Some(f), false) if f.tented[i] => return None,
                (Some(f), false) => f.solder[i],
                (_, true) => p.paste_expansion,
                _ => p.mask_expansion,
            };
            Some((p.id, value))
        })
        .collect()
}
/// The fabrication and inspection views use the same aperture geometry.
pub fn openings(
    state: &ProjectState,
    shapes: &[Copper],
    layer: u64,
    expansion: i64,
) -> Vec<Copper> {
    let side = usize::from(layer == 2);
    let lands: HashMap<_, _> = margins(state, layer, false)
        .into_iter()
        .map(|(id, n)| (id, n.unwrap_or(expansion)))
        .chain(
            state
                .pcb
                .board
                .primitives
                .iter()
                .filter(|p| {
                    p.kind == eda_model::primitive::Kind::Pad && !p.tented[usize::from(layer == 2)]
                })
                .map(|p| (p.id, p.mask_expansion.unwrap_or(expansion))),
        )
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
    let mut apertures = offset_lands(shapes, layer, &process, true, |s| {
        lands.get(&s.object_id).copied()
    });
    let mounting = state
        .pcb
        .board
        .mounting_holes
        .iter()
        .filter(|h| h.mask_open[side])
        .cloned()
        .map(|h| (h, None));
    for (hole, margin) in crate::geometry::footprint_bores(state)
        .into_iter()
        .map(|(hole, margin, _)| (hole, margin))
        .chain(mounting)
    {
        let radius = hole.diameter as f64 / 2. + margin.unwrap_or(expansion) as f64;
        if radius > 0. {
            apertures.push(Copper {
                clearance: 0,
                object_id: hole.id,
                net_id: None,
                layers: layer,
                drill: None,
                shape: Shape::Circle(hole.position.into(), radius),
            });
        }
    }
    append_drawn_windows(state, layer, false, &Default::default(), &mut apertures);
    apertures.extend(free_windows(state, layer, false));
    apertures
}

/// Through pads require explicit stencil opt-in on the component face.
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
    let margins = margins(state, layer, true);
    let pads: HashMap<_, _> = state
        .pcb
        .pads
        .iter()
        .filter(|p| !omitted.contains(&p.component_id))
        .filter_map(|p| Some((p.id, margins.get(&p.id)?.unwrap_or(expansion))))
        .chain(
            state
                .pcb
                .board
                .primitives
                .iter()
                .filter(|p| {
                    p.kind == eda_model::primitive::Kind::Pad && !p.tented[usize::from(layer == 2)]
                })
                .map(|p| (p.id, p.paste_expansion.unwrap_or(expansion))),
        )
        .collect();
    let process = process_windows(state, true);
    let mut apertures = offset_lands(shapes, layer, &process, false, |s| {
        if allows_paste(s, layer, &process) {
            pads.get(&s.object_id).copied()
        } else {
            None
        }
    });
    append_drawn_windows(state, layer, true, &omitted, &mut apertures);
    apertures.extend(free_windows(state, layer, true));
    apertures
}

fn free_windows(
    state: &ProjectState,
    layer: u64,
    paste: bool,
) -> impl Iterator<Item = Copper> + '_ {
    use eda_model::primitive::Kind;
    let kind = if paste { Kind::Paste } else { Kind::Mask };
    state
        .pcb
        .board
        .primitives
        .iter()
        .filter(move |p| p.kind == kind && p.layers() == layer)
        .map(crate::primitive::pad)
}
pub fn process_artwork(
    state: &ProjectState,
    layer: u64,
    paste: bool,
    variant: Option<&eda_model::project::AssemblyVariant>,
) -> Vec<eda_model::schematic::SymbolStroke> {
    let mut result = Vec::new();
    if !paste {
        for g in &state.pcb.board.graphics {
            if g.material == eda_model::pcb::GraphicMaterial::SolderMask
                && layer == if g.bottom { 2 } else { 1 }
            {
                result.extend(
                    g.triangles
                        .iter()
                        .map(|t| eda_model::schematic::SymbolStroke {
                            ink: Default::default(),
                            id: g.id,
                            vertices: t.to_vec(),
                            width: 0,
                            filled: true,
                        }),
                );
            }
        }
    }
    let defs: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .filter(|fp| {
            if paste {
                !fp.paste_artwork.is_empty()
            } else {
                !fp.mask_artwork.is_empty()
            }
        })
        .map(|fp| (fp.id, fp))
        .collect();
    if defs.is_empty() {
        return result;
    }
    for component in &state.pcb.components {
        if layer != (if component.bottom { 2 } else { 1 })
            || paste
                && variant.is_some_and(|v| {
                    v.vary_paste
                        && v.parts
                            .get(&component.source_component_id)
                            .is_some_and(|p| p.not_fitted)
                })
        {
            continue;
        }
        if let Some(fp) = defs.get(&component.footprint_id) {
            for path in if paste {
                &fp.paste_artwork
            } else {
                &fp.mask_artwork
            } {
                let mut path = path.clone();
                // A library primitive can have many placed instances.
                path.id = component.id;
                for p in &mut path.vertices {
                    let delta = crate::geometry::rotate(*p, component.rotation, component.bottom);
                    *p = eda_model::Point::new(
                        component.position.x + delta.x,
                        component.position.y + delta.y,
                    );
                }
                result.push(path);
            }
        }
    }
    result
}

fn append_drawn_windows(
    state: &ProjectState,
    layer: u64,
    paste: bool,
    omitted: &std::collections::HashSet<Id>,
    apertures: &mut Vec<Copper>,
) {
    let definitions: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .filter(|fp| !fp.process_windows.is_empty())
        .map(|fp| (fp.id, fp))
        .collect();
    if definitions.is_empty() {
        return;
    }
    for component in &state.pcb.components {
        if layer != (if component.bottom { 2 } else { 1 }) || omitted.contains(&component.id) {
            continue;
        }
        let Some(fp) = definitions.get(&component.footprint_id) else {
            continue;
        };
        for window in fp
            .process_windows
            .iter()
            .filter(|w| if paste { w.paste } else { w.mask })
        {
            let offset =
                crate::geometry::rotate(window.position, component.rotation, component.bottom);
            let (x, y) = (
                (component.position.x + offset.x) as f64,
                (component.position.y + offset.y) as f64,
            );
            let (w, h) = if matches!(component.rotation, 90 | 270) {
                (window.height, window.width)
            } else {
                (window.width, window.height)
            };
            let lo = P {
                x: x - w as f64 / 2.,
                y: y - h as f64 / 2.,
            };
            let hi = P {
                x: x + w as f64 / 2.,
                y: y + h as f64 / 2.,
            };
            apertures.push(Copper {
                clearance: 0,
                object_id: component.id,
                net_id: None,
                layers: layer,
                drill: None,
                shape: if window.radius == 0 {
                    Shape::Rect(lo, hi)
                } else {
                    Shape::RoundedRect(lo, hi, window.radius as f64)
                },
            });
        }
    }
}

// A drawn process opening belongs to the footprint, independent of board-rule expansion.
pub(crate) struct PlacedWindow {
    pub aperture: Aperture,
    rotated: bool,
    front: u64,
}

pub(crate) fn allows_paste(
    shape: &Copper,
    layer: u64,
    process: &HashMap<Id, PlacedWindow>,
) -> bool {
    shape.layers == layer && shape.drill.is_none()
        || shape.drill.is_some()
            && process
                .get(&shape.object_id)
                .is_some_and(|w| w.front == layer && w.aperture == Aperture::Land)
}

pub(crate) fn process_windows(state: &ProjectState, paste: bool) -> HashMap<Id, PlacedWindow> {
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
    let parents: HashMap<_, _> = state.pcb.components.iter().map(|c| (c.id, c)).collect();
    state
        .pcb
        .pads
        .iter()
        .filter_map(|p| {
            let parent = parents.get(&p.component_id)?;
            Some((
                p.id,
                PlacedWindow {
                    aperture: *models.get(&p.footprint_pad_id)?,
                    rotated: matches!(parent.rotation, 90 | 270),
                    front: if parent.bottom { 2 } else { 1 },
                },
            ))
        })
        .collect()
}

fn offset_lands(
    shapes: &[Copper],
    layer: u64,
    process: &HashMap<Id, PlacedWindow>,
    mask: bool,
    expansion: impl Fn(&Copper) -> Option<i64>,
) -> Vec<Copper> {
    shapes
        .iter()
        .filter(|s| s.layers & layer != 0)
        .filter_map(|s| {
            let amount = expansion(s)?;
            let shape = match process.get(&s.object_id).map(|w| (w.aperture, w.rotated)) {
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
                // A radial mask margin sweeps a disk around each sharp corner.
                // Explicit windows and stencil apertures keep their own shape.
                _ => {
                    let base = match s.shape {
                        Shape::Rect(a, b) if mask && amount > 0 => Shape::RoundedRect(a, b, 0.),
                        other => other,
                    };
                    offset(base, amount as f64)?
                }
            };
            Some(Copper {
                shape,
                layers: layer,
                ..*s
            })
        })
        .collect()
}

pub(crate) fn offset(shape: Shape, amount: f64) -> Option<Shape> {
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

    #[test]
    fn positive_mask_margin_rounds_sharp_lands_without_changing_paste() {
        let land = Copper {
            clearance: 0,
            object_id: Id::new_v4(),
            net_id: None,
            layers: 1,
            drill: None,
            shape: Shape::Rect(P { x: 0., y: 0. }, P { x: 100., y: 60. }),
        };
        let aperture = |mask| offset_lands(&[land], 1, &HashMap::new(), mask, |_| Some(5))[0].shape;
        assert!(matches!(aperture(true),Shape::RoundedRect(a,b,5.) if a.x == -5. && b.y == 65.));
        assert!(matches!(aperture(false),Shape::Rect(a,b) if a.x == -5. && b.y == 65.));
    }
}
