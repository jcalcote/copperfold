//! Place extended library geometry in the same frame as the copper primitives.
use crate::geometry::{P, Shape, rotate};
use eda_model::{Id, Point, ProjectState};
#[derive(Default)]
pub struct Artwork {
    pub slots: Vec<(Id, Shape)>,
    pub regions: Vec<Region>,
}
pub struct Region {
    pub id: Id,
    pub net: Option<Id>,
    pub bit: u64,
    pub legend: bool,
    pub points: Vec<Point>,
    pub width: i64,
    pub filled: bool,
}
pub fn placed(state: &ProjectState) -> Artwork {
    let mut out = Artwork::default();
    out.regions
        .extend(state.pcb.board.fixed_copper.iter().map(|item| Region {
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
                let dx = (slot.width - p.drill) / 2;
                let dy = (slot.height - p.drill) / 2;
                let end = |sign: i64| {
                    P::from(at(Point::new(
                        p.position.x + sign * dx,
                        p.position.y + sign * dy,
                    )))
                };
                out.slots
                    .push((pad.id, Shape::Capsule(end(-1), end(1), p.drill as f64 / 2.)));
            }
        }
        for (path, pad, legend) in fp
            .details
            .copper
            .iter()
            .map(|r| (&r.outline, r.pad.and_then(land), false))
            .chain(fp.details.top_legend.iter().map(|p| (p, None, true)))
        {
            out.regions.push(Region {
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
