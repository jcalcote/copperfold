//! Design intent survives repour. Computed groups, scores and trials do not.
use crate::{Id, Layer, Pcb};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Topology {
    #[default]
    Shortest,
    Horizontal,
    Vertical,
    Star,
    Daisy,
    MidDriven,
    Balanced,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Source,
    #[default]
    Load,
    Terminator,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Any,
    Track,
    Via,
    Pad,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Intent {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_stub_um: Option<u32>,
    pub topology: Topology,
    /// Source first. Unlisted loads follow in stable document order.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub roles: BTreeMap<Id, Role>,
    pub order: Vec<Id>,
    pub branches: u8,
    pub from_to: Vec<[Id; 2]>,
    pub priority: u8,
    pub allowed: Vec<Layer>,
    pub protect: bool,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Matrix {
    pub first: Kind,
    pub second: Kind,
    pub same_net: bool,
    pub gap_um: u32,
    pub layer: Option<Layer>,
    pub room: Option<String>,
    pub net: Option<Id>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Escape {
    pub axial: bool,
    pub no_via_under_smd: bool,
    pub first_bend_um: u32,
    pub via_distance_um: u32,
    pub neck_below_um: u32,
    pub max_neck_um: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Costs {
    pub length: u32,
    pub bend: u32,
    pub via: u32,
    pub wrong_way: u32,
    pub congestion: u32,
    pub timing: u32,
}
impl Default for Costs {
    fn default() -> Self {
        Self {
            length: 1,
            bend: 250,
            via: 5000,
            wrong_way: 1,
            congestion: 100,
            timing: 10000,
        }
    }
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Plan {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub check_apertures: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub check_thermals: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_angle_deg: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_plane_um: Option<u32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub check_unassigned: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub check_incomplete: bool,
    pub nets: BTreeMap<Id, Intent>,
    /// Undirected preferred headings in degrees from +X.
    pub directions: Vec<(Layer, u16)>,
    pub matrix: Vec<Matrix>,
    pub escape: Escape,
    pub costs: Costs,
}
impl Plan {
    pub fn permits_layer(&self, net: Id, layer: Layer) -> bool {
        self.nets
            .get(&net)
            .is_none_or(|intent| intent.allowed.is_empty() || intent.allowed.contains(&layer))
    }

    pub fn empty(&self) -> bool {
        self == &Self::default()
    }
    pub fn validate(&self, p: &Pcb) -> Result<(), &'static str> {
        if self.min_angle_deg.is_some_and(|a| !(1..=180).contains(&a))
            || self.max_plane_um == Some(0)
        {
            return Err("Use a minimum track angle of 1–180° and a positive plane distance");
        }
        let signal = |l: &Layer| p.board.signal(*l);
        for (id, i) in &self.nets {
            let net = p
                .nets
                .iter()
                .find(|n| n.id == *id)
                .ok_or("Unknown planning net")?;
            let mut seen = HashSet::new();
            let mut edges = HashSet::new();
            if i.max_stub_um.is_some()
                && !matches!(
                    i.topology,
                    Topology::Daisy | Topology::MidDriven | Topology::Balanced
                )
            {
                return Err("Stub length requires a daisy-chain topology");
            }
            let mut allowed = HashSet::new();
            if !i.allowed.iter().all(|l| allowed.insert(l.bit())) {
                return Err("Choose each permitted layer only once");
            }
            if i.priority > 100
                || i.branches > 64
                || i.roles.keys().any(|id| !net.member_pad_ids.contains(id))
                || !i.allowed.iter().all(signal)
                || i.order
                    .iter()
                    .any(|pad| !net.member_pad_ids.contains(pad) || !seen.insert(pad))
                || i.from_to.iter().any(|&[a, b]| {
                    a == b
                        || !net.member_pad_ids.contains(&a)
                        || !net.member_pad_ids.contains(&b)
                        || !edges.insert((a.min(b), a.max(b)))
                })
            {
                return Err("Check net pads, priority, From-Tos and signal layers");
            }
        }
        let mut layers = HashSet::new();
        if self
            .directions
            .iter()
            .any(|(l, d)| !signal(l) || *d >= 180 || !layers.insert(l.bit()))
        {
            return Err("Use one direction per signal layer, 0–179 degrees");
        }
        for r in &self.matrix {
            if !(1..=100000).contains(&r.gap_um)
                || r.layer.is_some_and(|l| !signal(&l))
                || r.net.is_some_and(|id| !p.nets.iter().any(|n| n.id == id))
                || r.room
                    .as_ref()
                    .is_some_and(|s| !p.board.placement.rooms.iter().any(|r| &r.name == s))
            {
                return Err("Check matrix clearance, room, layer or net");
            }
        }
        let x = &self.escape;
        if (x.neck_below_um == 0) != (x.max_neck_um == 0) {
            return Err("Provide both neck width threshold and length limit");
        }
        Ok(())
    }
}
