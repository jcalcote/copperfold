//! Footprint-local rule areas follow every occurrence through rotation and flipping.
use crate::geometry::{self, Copper, P, Shape};
use eda_model::{Id, Point, ProjectState, schematic::FootprintKeepout};
use std::collections::{HashMap, HashSet};

pub struct PlacedKeepout<'a> {
    pub owner: Id,
    pub layers: u64,
    pub contour: Vec<Point>,
    pub(crate) rules: &'a FootprintKeepout,
}

pub fn placed(state: &ProjectState) -> Vec<PlacedKeepout<'_>> {
    let defs: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .filter(|f| !f.keepouts.is_empty())
        .map(|f| (f.id, &f.keepouts))
        .collect();
    if defs.is_empty() {
        return Vec::new();
    }
    let mut areas = Vec::new();
    for c in &state.pcb.components {
        for rules in defs.get(&c.footprint_id).into_iter().flat_map(|r| r.iter()) {
            let contour = rules
                .polygon
                .iter()
                .map(|&p| {
                    let offset = geometry::rotate(p, c.rotation, c.bottom);
                    Point::new(c.position.x + offset.x, c.position.y + offset.y)
                })
                .collect();
            areas.push(PlacedKeepout {
                owner: c.id,
                layers: if c.bottom {
                    ((rules.layers & 1) << 1) | ((rules.layers & 2) >> 1)
                } else {
                    rules.layers
                },
                contour,
                rules,
            });
        }
    }
    areas
}

fn intersects(shape: Shape, polygon: &[P]) -> bool {
    geometry::inside_polygon(shape.center().into(), polygon)
        || polygon
            .iter()
            .zip(polygon.iter().cycle().skip(1))
            .any(|(&a, &b)| geometry::separation(shape, Shape::Capsule(a, b, 0.)) == 0.)
}

/// One entry per offending object and keepout owner. The component placement
/// envelope uses the same local bounds as native placement and selection.
pub fn violations(state: &ProjectState, copper: &[Copper]) -> Vec<(Id, Id, Point)> {
    let areas = placed(state);
    if areas.is_empty() {
        return Vec::new();
    }
    let tracks: HashSet<_> = state.pcb.tracks.iter().map(|t| t.id).collect();
    let vias: HashSet<_> = state.pcb.vias.iter().map(|v| v.id).collect();
    let pads: HashSet<_> = state.pcb.pads.iter().map(|p| p.id).collect();
    let definitions: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .map(|f| (f.id, f))
        .collect();
    let mut seen = HashSet::new();
    let mut hits = Vec::new();
    for area in areas {
        let poly: Vec<_> = area.contour.iter().copied().map(P::from).collect();
        let mut check = |id, shape| {
            if !seen.contains(&(area.owner, id)) && intersects(shape, &poly) {
                seen.insert((area.owner, id));
                hits.push((area.owner, id, shape.center()));
            }
        };
        for s in copper.iter().filter(|s| s.layers & area.layers != 0) {
            if area.rules.tracks && tracks.contains(&s.object_id)
                || area.rules.vias && vias.contains(&s.object_id)
                || area.rules.pads && pads.contains(&s.object_id)
            {
                check(s.object_id, s.shape);
            }
        }
        if area.rules.footprints {
            for c in
                state.pcb.components.iter().filter(|c| {
                    c.id != area.owner && area.layers & (if c.bottom { 2 } else { 1 }) != 0
                })
            {
                let Some(fp) = definitions.get(&c.footprint_id) else {
                    continue;
                };
                let [a, b] = geometry::placed_footprint_corners(c, geometry::footprint_bounds(fp));
                check(
                    c.id,
                    Shape::Rect(
                        Point::new(a.x.min(b.x), a.y.min(b.y)).into(),
                        Point::new(a.x.max(b.x), a.y.max(b.y)).into(),
                    ),
                );
            }
        }
    }
    hits
}
