//! Mechanical drawing identities are independent of display numbers and of foil order.
use crate::{
    Id,
    footprint_view::{Layer, Mechanical, Profile},
    schematic::DrawingPath,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ink {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub curve: Option<crate::marks::Curve>,
    pub pattern: String,
    pub fill: bool,
    pub hidden: bool,
    pub mirror: bool,
    pub horizontal: i8,
    pub vertical: i8,
    pub font_width: i64,
    pub field: String,
    pub locked: bool,
    pub millidegrees: u16,
    /// Remaining thousandths of a millidegree on a placed drawing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub microdegrees: Option<u16>,
}
impl Ink {
    pub fn angle(&self, whole: u16) -> crate::Angle {
        crate::Angle::from(whole)
            + crate::Angle::from_micro(
                i32::from(self.millidegrees) * 1000
                    + i32::from(self.microdegrees.unwrap_or_default()),
            )
    }
    pub fn set_angle(&mut self, whole: &mut u16, angle: crate::Angle) {
        *whole = (angle.micro() / 1_000_000) as u16;
        self.millidegrees = (angle.micro() / 1000 % 1000) as u16;
        let tail = (angle.micro() % 1000) as u16;
        self.microdegrees = (tail != 0).then_some(tail);
    }
    pub fn empty(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawingLayer {
    pub id: Id,
    pub bottom_id: Option<Id>,
    /// Source keys stay fixed across name and number changes.
    pub sources: Vec<String>,
    pub definition: Mechanical,
}
impl DrawingLayer {
    pub fn sides(&self) -> impl Iterator<Item = (Id, &Layer)> {
        std::iter::once((self.id, &self.definition.first))
            .chain(self.bottom_id.zip(self.definition.bottom.as_ref()))
    }
    pub fn contains(&self, id: Id) -> bool {
        self.id == id || self.bottom_id == Some(id)
    }
    pub fn side(&self, source: &str, flip: bool) -> Id {
        if let Some(bottom) = self.bottom_id
            && (self.sources.get(1).is_some_and(|s| s == source) ^ flip)
        {
            bottom
        } else {
            self.id
        }
    }
    pub fn label(&self, id: Id) -> String {
        let (name, prefix) = if self.bottom_id == Some(id) {
            (&self.definition.bottom.as_ref().unwrap().name, "Bottom ")
        } else {
            (
                &self.definition.first.name,
                if self.bottom_id.is_some() { "Top " } else { "" },
            )
        };
        if name.starts_with(prefix) {
            name.clone()
        } else {
            format!("{prefix}{name}")
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drawings {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<crate::marks::ProfileSpan>,
    pub layers: Vec<DrawingLayer>,
    /// Only occurrences with different artwork need their own local paths.
    pub overrides: BTreeMap<Id, Vec<DrawingPath>>,
}
impl Drawings {
    pub fn empty(&self) -> bool {
        self.layers.is_empty() && self.overrides.is_empty() && self.outline.is_empty()
    }
    pub fn get(&self, id: Id) -> Option<&Layer> {
        self.layers
            .iter()
            .flat_map(DrawingLayer::sides)
            .find(|(i, _)| *i == id)
            .map(|(_, l)| l)
    }
    pub fn source(&self, key: &str) -> Option<&DrawingLayer> {
        self.layers
            .iter()
            .find(|m| m.sources.iter().any(|s| s == key))
    }
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = BTreeSet::new();
        let mut keys = BTreeSet::new();
        let mut profile = Profile::default();
        for m in &self.layers {
            if m.bottom_id.is_some() != m.definition.bottom.is_some()
                || !m.sources.is_empty()
                    && m.sources.len() != 1 + usize::from(m.bottom_id.is_some())
                || m.sources.iter().any(|s| s.is_empty() || !keys.insert(s))
                || m.sides().any(|(id, _)| id.is_nil() || !ids.insert(id))
            {
                return Err("Conflicting mechanical layer identity".into());
            }
            if m.definition.numbers().contains(&Some(1)) {
                return Err("Mechanical 1 is reserved".into());
            }
            // Imported display aliases can contain punctuation forbidden in
            // library template names. They are never filesystem paths.
            let mut definition = m.definition.clone();
            for l in std::iter::once(&mut definition.first).chain(&mut definition.bottom) {
                if !m.sources.is_empty()
                    && !l.name.trim().is_empty()
                    && !l.name.chars().any(char::is_control)
                {
                    l.name = "source".into();
                }
            }
            profile.mechanical.push(definition);
        }
        profile.validate()
    }
}
