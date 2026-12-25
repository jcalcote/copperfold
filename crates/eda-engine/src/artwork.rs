//! Place extended library geometry in the same frame as the copper primitives.
use crate::geometry::{P, Shape, rotate};
use eda_model::{Id, Point, ProjectState};
#[derive(Default)]
pub struct Artwork {
    pub slots: Vec<(Id, Shape)>,
    pub regions: Vec<Region>,
}
pub struct Region {
    pub pad_clearance: Option<i64>,
    pub id: Id,
    pub net: Option<Id>,
    pub bit: u64,
    pub legend: bool,
    pub points: Vec<Point>,
    pub width: i64,
    pub filled: bool,
}
impl Region {
    pub fn kind(&self) -> usize {
        use crate::checks::physical::{PAD, REGION};
        if self.pad_clearance.is_some() {
            PAD
        } else {
            REGION
        }
    }
    pub fn clearance(&self) -> i64 {
        self.pad_clearance.unwrap_or_default()
    }
    pub(crate) fn edges(&self, points: &[P]) -> impl Iterator<Item = Shape> {
        points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .take(if self.filled {
                points.len()
            } else {
                points.len().saturating_sub(1)
            })
            .map(|(&a, &b)| Shape::Capsule(a, b, self.width as f64 / 2.))
    }
    pub(crate) fn distance(&self, points: &[P], shape: Shape) -> f64 {
        if self.filled && crate::geometry::inside_polygon(shape.center().into(), points) {
            0.
        } else {
            self.edges(points)
                .map(|edge| crate::geometry::separation(edge, shape))
                .fold(f64::INFINITY, f64::min)
        }
    }
}
pub fn placed(state: &ProjectState) -> Artwork {
    let mut out = Artwork::default();
    out.regions
        .extend(state.pcb.board.fixed_copper.iter().map(|item| Region {
            pad_clearance: None,
            id: item.id,
            net: item.net_id,
            bit: item.bit(),
            legend: false,
            points: item.vertices.clone(),
            width: 0,
            filled: true,
        }));
    for g in &state.pcb.board.graphics {
        if g.material == eda_model::pcb::GraphicMaterial::Copper {
            out.regions.extend(g.triangles.iter().map(|t| Region {
                pad_clearance: None,
                id: g.id,
                net: None,
                bit: if g.bottom { 2 } else { 1 },
                legend: false,
                points: t.to_vec(),
                width: 0,
                filled: true,
            }));
        }
    }
    for c in &state.pcb.components {
        let Some(fp) = state
            .footprints
            .footprints
            .iter()
            .find(|fp| fp.id == c.footprint_id && !fp.details.is_empty())
        else {
            continue;
        };
        let at = |p| {
            let d = rotate(p, c.rotation, c.bottom);
            Point::new(c.position.x + d.x, c.position.y + d.y)
        };
        let land = |id| {
            state
                .pcb
                .pads
                .iter()
                .find(|p| p.component_id == c.id && p.footprint_pad_id == id)
        };
        for slot in &fp.details.slots {
            if let Some(p) = fp.pads.iter().find(|p| p.id == slot.pad)
                && let Some(pad) = land(p.id)
            {
                out.slots.push((
                    pad.id,
                    crate::geometry::placed_bore(
                        p,
                        Some(slot),
                        at(p.position).into(),
                        c.rotation,
                        c.bottom,
                    ),
                ));
            }
        }
        let mut custom = std::collections::HashSet::new();
        for p in fp.pads.iter().filter(|p| p.custom.is_some()) {
            let Some(pad) = land(p.id) else { continue };
            custom.insert(p.id);
            for path in crate::custom_land::contours(fp, p, 0) {
                out.regions.push(Region {
                    pad_clearance: Some(p.clearance.unwrap_or_default()),
                    id: pad.id,
                    net: pad.net_id,
                    bit: if c.bottom { 2 } else { 1 },
                    legend: false,
                    points: path.into_iter().map(at).collect(),
                    width: 0,
                    filled: true,
                });
            }
        }
        for (path, pad, legend) in fp
            .details
            .copper
            .iter()
            .filter(|r| !r.pad.is_some_and(|id| custom.contains(&id)))
            .map(|r| (&r.outline, r.pad.and_then(land), false))
            .chain(fp.details.top_legend.iter().map(|p| (p, None, true)))
        {
            out.regions.push(Region {
                pad_clearance: pad
                    .and_then(|placed| fp.pads.iter().find(|p| p.id == placed.footprint_pad_id))
                    .map(|p| p.clearance.unwrap_or(0)),
                id: pad.map_or(c.id, |p| p.id),
                net: pad.and_then(|p| p.net_id),
                bit: if c.bottom { 2 } else { 1 },
                legend,
                points: path.vertices.iter().copied().map(at).collect(),
                width: path.width,
                filled: path.filled,
            });
        }
    }
    out
}
impl Artwork {
    pub fn bore(&self, id: Id, center: P, radius: f64) -> Shape {
        self.slots
            .iter()
            .find(|s| s.0 == id)
            .map_or(Shape::Circle(center, radius), |s| s.1)
    }
}

/// Positive filled pad extensions. A pad number alone cannot bridge a gap
/// between the land and a disconnected piece of footprint artwork.
pub(crate) fn has_extensions(s: &ProjectState) -> bool {
    s.footprints.footprints.iter().any(|f| {
        f.details
            .copper
            .iter()
            .any(|r| r.pad.is_some() && r.outline.filled)
    })
}
pub(crate) struct Extension {
    pub pad: Id,
    pub bit: u64,
    pub ring: Vec<P>,
}
pub(crate) fn extensions(s: &ProjectState, members: &[&crate::geometry::Copper]) -> Vec<Extension> {
    if !has_extensions(s) {
        return vec![];
    }
    // Avoid placing every graphic on the board for every checked net.
    use std::collections::{HashMap, HashSet};
    let ids: HashSet<_> = members.iter().map(|c| c.object_id).collect();
    let pads: HashMap<_, _> = s
        .pcb
        .pads
        .iter()
        .filter(|p| ids.contains(&p.id))
        .map(|p| ((p.component_id, p.footprint_pad_id), p.id))
        .collect();
    let mut pending = Vec::new();
    for c in &s.pcb.components {
        let Some(fp) = s
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == c.footprint_id)
        else {
            continue;
        };
        for p in fp.pads.iter().filter(|p| p.custom.is_some()) {
            if let Some(&pad) = pads.get(&(c.id, p.id)) {
                for ring in crate::custom_land::contours(fp, p, 0) {
                    pending.push(Extension {
                        pad,
                        bit: if c.bottom { 2 } else { 1 },
                        ring: ring
                            .into_iter()
                            .map(|v| {
                                let d = rotate(v, c.rotation, c.bottom);
                                P::from(Point::new(c.position.x + d.x, c.position.y + d.y))
                            })
                            .collect(),
                    });
                }
            }
        }
        for region in &fp.details.copper {
            if region
                .pad
                .is_some_and(|id| fp.pads.iter().any(|p| p.id == id && p.custom.is_some()))
            {
                continue;
            }
            let Some(&pad) = region.pad.and_then(|id| pads.get(&(c.id, id))) else {
                continue;
            };
            let path = &region.outline;
            if !path.filled || path.vertices.len() < 3 {
                continue;
            }
            let ring = path
                .vertices
                .iter()
                .map(|&v| {
                    let delta = rotate(v, c.rotation, c.bottom);
                    P::from(Point::new(c.position.x + delta.x, c.position.y + delta.y))
                })
                .collect();
            pending.push(Extension {
                pad,
                bit: if c.bottom { 2 } else { 1 },
                ring,
            });
        }
    }
    let mut attached = Vec::<Extension>::new();
    loop {
        let before = pending.len();
        pending.retain_mut(|r| {
            let rings = std::slice::from_ref(&r.ring);
            if members.iter().any(|c| {
                c.object_id == r.pad
                    && c.layers & r.bit != 0
                    && crate::pours::touches(c.shape, rings)
            }) || attached.iter().any(|a| {
                a.bit == r.bit && a.pad == r.pad && crate::fixed_copper::meets(&a.ring, rings)
            }) {
                attached.push(Extension {
                    pad: r.pad,
                    bit: r.bit,
                    ring: std::mem::take(&mut r.ring),
                });
                false
            } else {
                true
            }
        });
        if pending.len() == before {
            break;
        }
    }
    attached
}
