//! User-defined signal paths, manufacturer geometry and time-of-flight data.
use crate::{Id, Layer};
use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Plan {
    pub paths: Vec<Path>,
    pub profiles: Vec<Profile>,
    pub pins: std::collections::BTreeMap<Id, u32>,
    pub package_fs_mm: Option<u32>,
    pub barrel_fs_mm: Option<u32>,
}
impl Plan {
    pub fn empty(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Path {
    pub name: String,
    /// KiCad length owner, separate from the net-based xSignal name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length_rule: Option<String>,
    pub legs: Vec<Leg>,
    pub group: String,
    pub profile: String,
    pub min_um: Option<crate::Microns>,
    pub max_um: Option<crate::Microns>,
    pub skew_um: Option<u32>,
    pub min_ps: Option<u32>,
    pub max_ps: Option<u32>,
    pub skew_ps: Option<u32>,
    pub max_vias: Option<u32>,
    pub return_um: Option<u32>,
    pub parallel_um: Option<u32>,
    pub proximity_um: Option<u32>,
    pub point_to_point: bool,
}
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Leg {
    pub start: Id,
    pub end: Id,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub name: String,
    pub layer: Layer,
    #[serde(default)]
    pub reference: Option<Layer>,
    #[serde(default)]
    pub reference_net: Option<Id>,
    #[serde(default)]
    pub fs_mm: Option<u32>,
    #[serde(default)]
    pub ohms: Option<u32>,
    #[serde(default)]
    pub width_um: Option<u32>,
    #[serde(default)]
    pub gap_um: Option<u32>,
}
