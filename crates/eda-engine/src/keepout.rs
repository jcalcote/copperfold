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
                layers: state.pcb.board.expand(if c.bottom {
                    ((rules.layers & 1) << 1) | ((rules.layers & 2) >> 1)
                } else {
                    rules.layers
                }),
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
    let mut manual = board_violations(state, copper);
    if areas.is_empty() {
        return manual;
    }
    let tracks: HashSet<_> = state
        .pcb
        .tracks
        .iter()
        .map(|t| t.id)
        .chain(
            state
                .pcb
                .board
                .primitives
                .iter()
                .filter(|o| o.stroke())
                .map(|o| o.id),
        )
        .collect();
    let vias: HashSet<_> = state.pcb.via_ids().collect();
    let pads: HashSet<_> = state.pcb.terminal_pad_ids().collect();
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
    manual.extend(hits);
    manual
}

use eda_model::primitive::Primitive;
pub(crate) fn areas(o: &Primitive) -> Vec<Vec<[f64; 2]>> {
    let path = o.path();
    if o.region() {
        let mut ring: Vec<_> = path.iter().map(|p| [p.x as f64, p.y as f64]).collect();
        if crate::pours::area(&ring) < 0. {
            ring.reverse()
        }
        return vec![ring];
    }
    path.windows(2)
        .map(|w| {
            crate::pours::envelope(
                Shape::Capsule(w[0].into(), w[1].into(), o.width as f64 / 2.),
                0.,
            )
        })
        .collect()
}
struct Boundary {
    ring: Vec<P>,
    radius: Option<f64>,
    clearance: f64,
}
impl Boundary {
    fn new(s: &ProjectState, o: &Primitive) -> Self {
        Self {
            ring: o.path().into_iter().map(Into::into).collect(),
            radius: (!o.region()).then_some(o.width as f64 / 2.),
            clearance: crate::checks::constraints(s).copper_clearance as f64,
        }
    }
    fn blocks(&self, shape: Shape) -> bool {
        let close = |gap: f64| gap <= 0. || gap < self.clearance;
        if let Some(r) = self.radius {
            self.ring
                .windows(2)
                .any(|w| close(geometry::separation(shape, Shape::Capsule(w[0], w[1], r))))
        } else {
            close(crate::fixed_copper::gap(&self.ring, shape))
        }
    }
    fn blocks_fill(&self, ring: &[P]) -> bool {
        geometry::inside_polygon(self.ring[0], ring)
            || ring
                .iter()
                .zip(ring.iter().cycle().skip(1))
                .any(|(&a, &b)| self.blocks(Shape::Capsule(a, b, 0.)))
    }
}
pub(crate) fn blocks_via(s: &ProjectState, shape: Shape) -> bool {
    s.pcb.board.primitives.iter().any(|o| {
        o.keepout()
            && o.restrictions[1]
            && s.pcb.board.expand(o.layers()) != 0
            && Boundary::new(s, o).blocks(shape)
    }) || placed(s).iter().any(|k| {
        k.layers != 0
            && k.rules.vias
            && intersects(
                shape,
                &k.contour.iter().copied().map(P::from).collect::<Vec<_>>(),
            )
    })
}
pub(crate) fn blocks_track(s: &ProjectState, shape: Shape, mask: u64) -> bool {
    s.pcb
        .board
        .primitives
        .iter()
        .filter(|o| o.keepout() && o.restrictions[0] && s.pcb.board.expand(o.layers()) & mask != 0)
        .any(|o| Boundary::new(s, o).blocks(shape))
}
pub(crate) fn board_violations(s: &ProjectState, copper: &[Copper]) -> Vec<(Id, Id, Point)> {
    let mut hits = vec![];
    let mut seen = HashSet::new();
    if !s.pcb.board.primitives.iter().any(|o| o.keepout()) {
        return hits;
    }
    let pad_ids: HashSet<_> = s.pcb.terminal_pad_ids().collect();
    let via_ids: HashSet<_> = s.pcb.via_ids().collect();
    // Wider stack lands have their own shapes, but only the common barrel carries a drill.
    let drilled: HashSet<_> = copper
        .iter()
        .filter(|c| c.drill.is_some())
        .map(|c| c.object_id)
        .collect();
    for o in s.pcb.board.primitives.iter().filter(|o| o.keepout()) {
        let boundary = Boundary::new(s, o);
        for c in copper
            .iter()
            .filter(|c| c.layers & s.pcb.board.expand(o.layers()) != 0)
        {
            let id = c.object_id;
            let category = if via_ids.contains(&id) {
                1
            } else if pad_ids.contains(&id) {
                if drilled.contains(&id) { 3 } else { 2 }
            } else {
                0
            };
            if o.restrictions[category] && boundary.blocks(c.shape) && seen.insert((o.id, id)) {
                hits.push((o.id, id, c.shape.center()));
            }
        }
        if o.restrictions[4] {
            for f in s
                .pcb
                .board
                .fixed_copper
                .iter()
                .filter(|f| f.bit() & s.pcb.board.expand(o.layers()) != 0)
            {
                if boundary.blocks_fill(&crate::fixed_copper::outline(f)) {
                    hits.push((o.id, f.id, f.vertices[0]));
                }
            }
        }
    }
    hits
}
