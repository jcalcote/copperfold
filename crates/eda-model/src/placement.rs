//! Board-only placement constraints. All outlines use native board coordinates.
use crate::{Id, Point};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Plan {
    /// Inner layer round lands. Zero requests CAM omission only if demonstrably unused.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub inner: BTreeMap<Id, Vec<(crate::Layer, u32)>>,
    pub locked: Vec<Id>,
    pub clearance_um: u32,
    pub heights_um: BTreeMap<Id, u32>,
    pub rooms: Vec<Room>,
}
impl Plan {
    pub fn empty(&self) -> bool {
        self == &Self::default()
    }
    pub fn retain(&mut self, ids: &std::collections::HashSet<Id>) {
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
    pub name: String,
    pub outline: Vec<Point>,
    pub members: Vec<Id>,
    #[serde(default)]
    pub max_height_um: u32,
    #[serde(default)]
    pub exclude_others: bool,
}
