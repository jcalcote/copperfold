//! A centerline graph cannot see a trace touching the side of an annulus,
//! a free stroke, a pad extension or a pour. Require all such contacts to be
//! accounted for before removing a span or a transition.
use super::*;
use crate::geometry::{Copper, P};

pub(super) struct Contacts {
    pub copper: Vec<Copper>,
    regions: Vec<(crate::artwork::Region, Vec<P>)>,
    fills: Vec<(Id, u64, Vec<Vec<P>>)>,
}

impl Contacts {
    pub fn new(state: &ProjectState) -> Self {
        Self {
            copper: crate::geometry::copper(state),
            regions: crate::artwork::placed(state)
                .regions
                .into_iter()
                .filter(|r| !r.legend)
                .map(|r| {
                    let points = r.points.iter().copied().map(Into::into).collect();
                    (r, points)
                })
                .collect(),
            fills: crate::pours::fill(state)
                .iter()
                .map(|f| (f.net, f.bit, f.outline()))
                .collect(),
        }
    }

    /// Explicit Un-Route Connection intentionally opens a path to a
    /// same-net pour or teardrop. Leave those areas in place. Keep all
    /// terminal, track, free stroke and other artwork checks in force.
    /// Automatic replacement and room removal use the full contact set.
    pub fn for_connection(state: &ProjectState, net: Id) -> Self {
        let mut contacts = Self::new(state);
        let drops: HashSet<_> = state
            .pcb
            .board
            .fixed_copper
            .iter()
            .filter(|area| {
                area.kind == eda_model::pcb::CopperKind::Teardrop && area.net_id == Some(net)
            })
            .map(|area| area.id)
            .collect();
        contacts
            .regions
            .retain(|(region, _)| !drops.contains(&region.id));
        contacts.fills.retain(|(id, _, _)| *id != net);
        contacts
    }

    pub fn outside_graph(
        &self,
        shape: Shape,
        layers: u64,
        routes: &HashMap<Id, &eda_model::Track>,
        known_land: impl Fn(Id) -> bool,
    ) -> bool {
        self.copper.iter().any(|other| {
            other.layers & layers != 0
                && !routes.contains_key(&other.object_id)
                && !known_land(other.object_id)
                && separation(shape, other.shape) == 0.
        }) || self
            .regions
            .iter()
            .any(|(r, points)| r.bit & layers != 0 && r.distance(points, shape) == 0.)
            || self
                .fills
                .iter()
                .any(|(_, bit, outline)| bit & layers != 0 && crate::pours::touches(shape, outline))
    }

    pub fn shared_via(
        &self,
        graph: &Network,
        vias: &[Id],
        path: &HashSet<usize>,
        routes: &HashMap<Id, &eda_model::Track>,
    ) -> bool {
        self.copper
            .iter()
            .filter(|land| vias.contains(&land.object_id))
            .any(|land| {
                // Check each land on every foil and each interval separately.
                // Other intervals of a partially removed record can survive.
                graph.pieces.iter().enumerate().any(|(i, piece)| {
                    !path.contains(&i)
                        && land.layers & piece.layer.bit() != 0
                        && separation(land.shape, piece.shape(routes[&piece.track].width)) == 0.
                }) || self.outside_graph(land.shape, land.layers, routes, |id| id == land.object_id)
            })
    }
}
