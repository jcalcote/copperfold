use crate::geometry::{Copper, P, Shape};
use eda_model::{Id, ProjectState, schematic::Aperture};
use std::collections::HashMap;

/// Shared by plotting and process DRC. Absent lands have no opening on
/// this face. A missing value inherits the project expansion.
pub(crate) fn margins(state: &ProjectState, layer: u64, paste: bool) -> HashMap<Id, Option<i64>> {
    let parents: HashMap<_, _> = state
        .pcb
        .components
        .iter()
        .map(|c| (c.id, c.bottom))
        .collect();
    let single: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .filter_map(|p| p.mask_side.map(|back| (p.id, back)))
        .collect();
    let mut lands: HashMap<_, _> = state
        .pcb
        .pads
        .iter()
        .filter_map(|p| {
            let i = usize::from(
                (layer == 2) ^ parents.get(&p.component_id).copied().unwrap_or_default(),
            );
            if !paste
                && single
                    .get(&p.footprint_pad_id)
                    .is_some_and(|back| usize::from(*back) != i)
            {
                return None;
            }
            let value = match (&p.faces, paste) {
                (Some(f), true) if f.no_paste => return None,
                (Some(f), false) if f.tented[i] => return None,
                (Some(f), false) => f.solder[i],
                (_, true) => p.paste_expansion,
                _ => p.mask_expansion,
            };
            Some((p.id, value))
        })
        .collect();
    let side = usize::from(layer == 2);
    for p in &state.pcb.board.primitives {
        if paste {
            if p.kind == eda_model::primitive::Kind::Pad && p.drill == 0 {
                lands.insert(p.id, p.paste_expansion);
            }
        } else if p.land() && !p.tented[side] {
            lands.insert(p.id, p.mask_expansion);
        }
    }
    if !paste {
        for via in &state.pcb.vias {
            if via.layer_mask & layer != 0 && !via.tented[side] {
                lands.insert(via.id, None);
            }
        }
    }
    lands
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
                .filter(|p| p.stroke() && p.mask_expansion.is_some() && !p.tented[side])
                .map(|p| (p.id, p.mask_expansion.unwrap_or(expansion))),
        )
        .collect();
    let process = process_windows(state, false);
    let custom = custom_ids(state);
    let mut apertures = offset_lands(state, shapes, layer, &process, true, |s| {
        if custom.contains(&s.object_id) {
            return None;
        }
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
        .filter(|(hole, _, _)| hole.mask_open[side])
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
    let omitted = omitted_paste(state, variant);
    let mut pads = margins(state, layer, true);
    if !omitted.is_empty() {
        for p in &state.pcb.pads {
            if omitted.contains(&p.component_id) {
                pads.remove(&p.id);
            }
        }
    }
    let process = process_windows(state, true);
    let custom = custom_ids(state);
    let mut apertures = offset_lands(state, shapes, layer, &process, false, |s| {
        if !custom.contains(&s.object_id) && allows_paste(s, layer, &process) {
            pads.get(&s.object_id).map(|v| v.unwrap_or(expansion))
        } else {
            None
        }
    });
    append_drawn_windows(state, layer, true, &omitted, &mut apertures);
    let holes: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .filter(|f| !f.holes.is_empty())
        .map(|f| (f.id, &f.holes))
        .collect();
    for c in &state.pcb.components {
        let Some(defs) = holes.get(&c.footprint_id) else {
            continue;
        };
        if omitted.contains(&c.id) {
            continue;
        }
        for h in defs
            .iter()
            .filter(|h| h.films.paste[usize::from((layer == 2) ^ c.bottom)])
        {
            let delta = crate::geometry::rotate(h.position, c.rotation, c.bottom);
            let at = eda_model::Point::new(c.position.x + delta.x, c.position.y + delta.y);
            let radius =
                h.diameter as f64 / 2. + h.films.paste_expansion.unwrap_or(expansion) as f64;
            if radius > 0. {
                apertures.push(Copper {
                    object_id: c.id,
                    clearance: 0,
                    net_id: None,
                    layers: layer,
                    drill: None,
                    shape: Shape::Circle(at.into(), radius),
                });
            }
        }
    }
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
        .chain(
            state
                .pcb
                .board
                .primitives
                .iter()
                .filter(move |p| p.layers() == layer)
                .flat_map(move |p| {
                    crate::legend::marks::film(
                        p,
                        if paste {
                            eda_model::marks::Film::Paste
                        } else {
                            eda_model::marks::Film::Mask
                        },
                    )
                }),
        )
}
fn omitted_paste(
    state: &ProjectState,
    variant: Option<&eda_model::project::AssemblyVariant>,
) -> std::collections::HashSet<Id> {
    if !variant.is_some_and(|v| v.vary_paste) {
        return Default::default();
    }
    let absent = crate::variants::absent(state, variant);
    state
        .pcb
        .components
        .iter()
        .filter(|c| absent.contains(&c.source_component_id))
        .map(|c| c.id)
        .collect()
}

pub(crate) fn custom_ids(s: &ProjectState) -> std::collections::HashSet<Id> {
    let defs: std::collections::HashSet<_> = s
        .footprints
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .filter(|p| p.custom.is_some())
        .map(|p| p.id)
        .collect();
    if defs.is_empty() {
        return Default::default();
    }
    s.pcb
        .pads
        .iter()
        .filter(|p| defs.contains(&p.footprint_pad_id))
        .map(|p| p.id)
        .collect()
}

/// Empty contours are reported by process DRC and block publication.
pub(crate) fn custom_windows(
    state: &ProjectState,
    layer: u64,
    paste: bool,
    variant: Option<&eda_model::project::AssemblyVariant>,
) -> Vec<eda_model::schematic::SymbolStroke> {
    use eda_model::schematic::SymbolStroke;
    let defs: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .flat_map(|f| {
            f.pads
                .iter()
                .filter(|p| p.custom.is_some() && crate::custom_land::enabled(p, paste))
                .map(move |p| (p.id, (f, p)))
        })
        .collect();
    if defs.is_empty() {
        return vec![];
    }
    let parents: HashMap<_, _> = state.pcb.components.iter().map(|c| (c.id, c)).collect();
    let rules = crate::checks::constraints(state);
    let default = match (paste, layer) {
        (true, 1) => rules.top_paste_expansion,
        (true, _) => rules.bottom_paste_expansion,
        (false, 1) => rules.top_mask_expansion,
        _ => rules.bottom_mask_expansion,
    }
    .unwrap_or_default();
    let omitted = omitted_paste(state, variant);
    let margins = margins(state, layer, paste);
    let mut result = vec![];
    for pad in &state.pcb.pads {
        let Some(&(f, p)) = defs.get(&pad.footprint_pad_id) else {
            continue;
        };
        let Some(c) = parents.get(&pad.component_id) else {
            continue;
        };
        if (layer == 2) != c.bottom || paste && omitted.contains(&c.id) {
            continue;
        }
        let Some(expansion) = margins.get(&pad.id) else {
            continue;
        };
        let mut rings = crate::custom_land::contours(f, p, expansion.unwrap_or(default));
        if rings.is_empty() {
            rings.push(vec![]);
        }
        for mut vertices in rings {
            for v in &mut vertices {
                let d = crate::geometry::rotate(*v, c.rotation, c.bottom);
                *v = eda_model::Point::new(c.position.x + d.x, c.position.y + d.y);
            }
            result.push(SymbolStroke {
                ink: Default::default(),
                id: pad.id,
                width: 0,
                filled: true,
                vertices,
            });
        }
    }
    result
}

pub fn process_artwork(
    state: &ProjectState,
    layer: u64,
    paste: bool,
    variant: Option<&eda_model::project::AssemblyVariant>,
) -> Vec<eda_model::schematic::SymbolStroke> {
    let mut result = custom_windows(state, layer, paste, variant);
    result.retain(|p| !p.vertices.is_empty());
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
    let omitted = omitted_paste(state, variant);
    for component in &state.pcb.components {
        if layer != (if component.bottom { 2 } else { 1 })
            || paste && omitted.contains(&component.id)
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
            let angle =
                (component.rotation + window.rotation.reflected(component.bottom)).degrees();
            let (w, h) = if matches!(angle, 90. | 270.) {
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
                shape: if angle % 90. != 0. {
                    Shape::Oriented(lo, hi, window.radius as f64, angle)
                } else if window.radius == 0 {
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
    angle: f64,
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
                .map(|proc| (p.id, (if paste { proc.paste } else { proc.mask }, p.frame)))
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
                    aperture: models.get(&p.footprint_pad_id)?.0,
                    angle: models[&p.footprint_pad_id]
                        .1
                        .angle(parent.rotation, parent.bottom),
                    front: if parent.bottom { 2 } else { 1 },
                },
            ))
        })
        .collect()
}

fn offset_lands(
    state: &ProjectState,
    shapes: &[Copper],
    layer: u64,
    process: &HashMap<Id, PlacedWindow>,
    mask: bool,
    expansion: impl Fn(&Copper) -> Option<i64>,
) -> Vec<Copper> {
    shapes
        .iter()
        .filter(|s| s.physical_layers(state) & layer != 0)
        .filter_map(|s| {
            let amount = expansion(s)?;
            let shape = match process.get(&s.object_id).map(|w| (w.aperture, w.angle)) {
                Some((Aperture::Closed, _)) => return None,
                Some((
                    Aperture::Window {
                        width,
                        height,
                        radius,
                    },
                    angle,
                )) => {
                    let (w, h) = if matches!(angle, 90. | 270.) {
                        (height, width)
                    } else {
                        (width, height)
                    };
                    let P { x, y } = s.shape.midpoint();
                    let a = P {
                        x: x - w as f64 / 2.,
                        y: y - h as f64 / 2.,
                    };
                    let b = P {
                        x: x + w as f64 / 2.,
                        y: y + h as f64 / 2.,
                    };
                    if angle % 90. != 0. {
                        Shape::Oriented(a, b, radius as f64, angle)
                    } else if radius > 0 {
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
                    let mut expanded = offset(base, amount as f64)?;
                    if !mask
                        && matches!(base, Shape::Oriented(_, _, 0., _))
                        && let Shape::Oriented(_, _, r, _) = &mut expanded
                    {
                        *r = 0.;
                    }
                    expanded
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
        Shape::Oriented(a, b, ..) | Shape::Rect(a, b) | Shape::RoundedRect(a, b, _) => {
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
            if let Shape::Oriented(_, _, r, t) = shape {
                return Some(Shape::Oriented(lo, hi, (r + amount).max(0.), t));
            }
            if let Shape::RoundedRect(_, _, r) = shape
                && r + amount > 0.
            {
                Some(Shape::RoundedRect(lo, hi, r + amount))
            } else {
                Some(Shape::Rect(lo, hi))
            }
        }
        Shape::Capsule(a, b, r) => (r + amount > 0.).then_some(Shape::Capsule(a, b, r + amount)),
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
        let aperture = |mask| {
            offset_lands(
                &crate::fixture::empty_project("Mask"),
                &[land],
                1,
                &HashMap::new(),
                mask,
                |_| Some(5),
            )[0]
            .shape
        };
        assert!(matches!(aperture(true),Shape::RoundedRect(a,b,5.) if a.x == -5. && b.y == 65.));
        assert!(matches!(aperture(false),Shape::Rect(a,b) if a.x == -5. && b.y == 65.));
    }
}
