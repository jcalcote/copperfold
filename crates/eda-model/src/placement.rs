//! Board-only placement constraints. All outlines use native board coordinates.
use crate::{Id, Point};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Plan {
    /// Imported source group identity and its expanded native object IDs.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub groups: BTreeMap<Id, Group>,
    /// Inner layer round lands. Zero requests CAM omission only if demonstrably unused.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub inner: BTreeMap<Id, Vec<(crate::Layer, u32)>>,
    /// Per-component permitted side, true for bottom, absent for either.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub required_bottom: BTreeMap<Id, bool>,
    pub locked: Vec<Id>,
    pub clearance_um: u32,
    pub heights_um: BTreeMap<Id, u32>,
    pub rooms: Vec<Room>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub name: String,
    pub members: Vec<Id>,
    pub rooms: Vec<String>,
}
impl Plan {
    pub fn empty(&self) -> bool {
        self == &Self::default()
    }
    pub fn retain(&mut self, ids: &std::collections::HashSet<Id>) {
        self.required_bottom.retain(|id, _| ids.contains(id));
        self.locked.retain(|i| ids.contains(i));
        self.heights_um.retain(|i, _| ids.contains(i));
        for r in &mut self.rooms {
            r.members.retain(|i| ids.contains(i));
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Room {
    /// Boundary and deletion lock. Independent of individual component locks.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Move the members only together with the outline.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub members_locked: bool,
    /// KiCad placement areas provide replication boundaries, not clearance rules.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub placement_only: bool,
    pub name: String,
    pub outline: Vec<Point>,
    pub members: Vec<Id>,
    #[serde(default)]
    pub max_height_um: u32,
    #[serde(default)]
    pub exclude_others: bool,
}
