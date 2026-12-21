//! Local drawing styles. No board stack or fabrication semantics.
use crate::{Footprint, FootprintLibrary};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const STANDARD: [&str; 9] = [
    "Top Layer",
    "Bottom Layer",
    "Top Overlay",
    "Bottom Overlay",
    "Top Solder Mask",
    "Bottom Solder Mask",
    "Top Paste",
    "Bottom Paste",
    "Multi-Layer",
];
pub const SINGLE: &[&str] = &[
    "Unassigned",
    "Assembly Notes",
    "Board",
    "Board Shape",
    "Dimensions",
    "Fab Notes",
    "Route Tool Path",
    "Sheet",
    "V Cut",
];
pub const PAIR: &[&str] = &[
    "Unassigned",
    "Assembly",
    "Coating",
    "Component Center",
    "Component Outline",
    "Courtyard",
    "Designator",
    "Dimensions",
    "Glue Points",
    "Gold Plating",
    "Value",
    "3D Body",
    "Die",
    "Wire Bonding",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    pub visible: bool,
    pub color: [u8; 3],
}
impl Style {
    pub fn new(color: [u8; 3]) -> Self {
        Self {
            visible: true,
            color,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub number: u16,
    pub name: String,
    pub style: Style,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mechanical {
    pub role: String,
    pub first: Layer,
    pub bottom: Option<Layer>,
}
impl Mechanical {
    pub fn numbers(&self) -> [Option<u16>; 2] {
        [
            Some(self.first.number),
            self.bottom.as_ref().map(|x| x.number),
        ]
    }
    pub fn typed(&self) -> bool {
        self.role != "Unassigned"
    }
    pub fn geometry(&self, f: &Footprint) -> bool {
        match self.role.as_str() {
            "Assembly" => !f.details.assembly.is_empty(),
            "Courtyard" => !f.details.courtyard.is_empty(),
            _ => false,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub standard: [Style; 9],
    pub mechanical: Vec<Mechanical>,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            standard: [
                [205, 70, 48],
                [70, 110, 250],
                [255, 235, 90],
                [220, 190, 55],
                [120, 200, 90],
                [90, 140, 100],
                [210, 210, 210],
                [165, 165, 165],
                [200, 110, 220],
            ]
            .map(Style::new),
            mechanical: vec![],
        }
    }
}

impl Profile {
    pub fn validate(&self) -> Result<(), String> {
        let mut used = BTreeSet::new();
        let mut roles = BTreeSet::new();
        for m in &self.mechanical {
            let pair = m.bottom.is_some();
            if !(if pair { PAIR } else { SINGLE }).contains(&m.role.as_str())
                || m.typed() && !roles.insert((pair, &m.role))
            {
                return Err(format!("Unknown or duplicate layer type {}", m.role));
            }
            for l in std::iter::once(&m.first).chain(&m.bottom) {
                if l.number == 0 || !used.insert(l.number) {
                    return Err(format!(
                        "Choose unused positive layer numbers · {}",
                        l.number
                    ));
                }
                if l.name.trim().is_empty()
                    || l.name.len() > 128
                    || l.name
                        .chars()
                        .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
                {
                    return Err("Use a short layer name without paths or control characters".into());
                }
            }
        }
        Ok(())
    }
}

/// The shared library namespace has one allocation per typed role, and
/// one owner (single layer or ordered pair) per physical layer number.
#[derive(Default)]
struct Definitions<'a> {
    numbers: BTreeMap<u16, &'a Mechanical>,
    roles: BTreeMap<(bool, &'a str), &'a Mechanical>,
}
impl Definitions<'_> {
    fn compatible(&self, m: &Mechanical) -> Result<(), String> {
        for n in m.numbers().into_iter().flatten() {
            if let Some(old) = self.numbers.get(&n)
                && (m.numbers() != old.numbers() || m.role != old.role)
            {
                return Err(format!(
                    "Mechanical {n} conflicts with {} · choose unused numbers or change the template",
                    old.role
                ));
            }
        }
        Ok(())
    }
}
impl FootprintLibrary {
    fn definitions(&self, excluding: Option<crate::Id>) -> Result<Definitions<'_>, String> {
        let mut defs = Definitions::default();
        for view in self.profile.iter().chain(
            self.footprints
                .iter()
                .filter(|f| Some(f.id) != excluding)
                .filter_map(|f| f.details.view.as_ref()),
        ) {
            view.validate()?;
            for m in &view.mechanical {
                defs.compatible(m)?;
                for n in m.numbers().into_iter().flatten() {
                    defs.numbers.insert(n, m);
                }
                if m.typed()
                    && let Some(old) = defs.roles.insert((m.bottom.is_some(), &m.role), m)
                    && m.numbers() != old.numbers()
                {
                    return Err(format!("Ambiguous {} layer assignment", m.role));
                }
            }
        }
        Ok(defs)
    }
    /// Views keep their own names and colors. Remap both sides together.
    pub fn resolve_profile(
        &self,
        mut view: Profile,
        excluding: Option<crate::Id>,
    ) -> Result<Profile, String> {
        view.validate()?;
        let defs = self.definitions(excluding)?;
        for m in &mut view.mechanical {
            if let Some(old) = defs.roles.get(&(m.bottom.is_some(), m.role.as_str())) {
                m.first.number = old.first.number;
                if let (Some(a), Some(b)) = (&mut m.bottom, &old.bottom) {
                    a.number = b.number
                }
            }
            defs.compatible(m)?;
        }
        view.validate()?;
        Ok(view)
    }
    pub fn validate_views(&self) -> Result<(), String> {
        self.definitions(None).map(|_| ())
    }
}
