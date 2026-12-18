//! Package measurements are in integer micrometres, independent of PCB native
//! coordinates. Missing limits never imply zero tolerance.
use crate::schematic::Body3d;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Source {
    pub document: String,
    pub revision: String,
    pub page: Option<u32>,
    pub drawing: String,
    pub method: Origin,
    pub confirmed: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    #[default]
    Manual,
    Datasheet,
    Agent,
    Calculated,
    Reference,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Dimension {
    pub min_um: Option<u32>,
    pub nominal_um: Option<u32>,
    pub max_um: Option<u32>,
    pub source: Option<Source>,
}
impl Dimension {
    pub fn nominal(um: u32) -> Self {
        Self {
            nominal_um: Some(um),
            ..Self::default()
        }
    }
    pub fn upper(&self) -> Option<u32> {
        self.max_um.or(self.nominal_um)
    }
    pub fn ordered(&self) -> bool {
        [self.min_um, self.nominal_um, self.max_um]
            .into_iter()
            .flatten()
            .is_sorted()
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RadialCan {
    pub diameter: Dimension,
    pub height: Dimension,
    pub standoff: Dimension,
    pub pitch: Dimension,
    pub lead: Dimension,
    /// Top view, positive left by default. The case origin is the midpoint.
    pub positive_right: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "family", rename_all = "snake_case")]
pub enum Housing {
    RadialCan(RadialCan),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub enum Lands {
    Calculated {
        diametral_allowance_um: u32,
        annular_ring_um: u32,
    },
    Manufacturer {
        finished_hole_um: u32,
        land_um: u32,
    },
    Custom {
        finished_hole_um: u32,
        land_um: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub generator: u16,
    pub designation: String,
    pub revision: String,
    pub source: Source,
    pub housing: Housing,
    pub lands: Lands,
    pub courtyard_um: u32,
    pub silk_clearance_um: u32,
}
impl Recipe {
    pub fn radial(diameter: u32, height: u32) -> Self {
        Self {
            generator: 1,
            designation: "Radial".into(),
            revision: "1".into(),
            source: Source::default(),
            housing: Housing::RadialCan(RadialCan {
                diameter: Dimension::nominal(diameter),
                height: Dimension::nominal(height),
                standoff: Dimension::nominal(0),
                pitch: Dimension::nominal(5000),
                lead: Dimension::nominal(600),
                positive_right: false,
            }),
            lands: Lands::Calculated {
                diametral_allowance_um: 300,
                annular_ring_um: 400,
            },
            courtyard_um: 250,
            silk_clearance_um: 200,
        }
    }
    pub fn examples() -> [Self; 3] {
        [(10000, 12500), (10000, 20000), (12500, 12500)].map(|(d, h)| Self::radial(d, h))
    }
}

/// Physical terminal center at the mounting plane, in the footprint frame.
/// A lead is independent of the amount of copper and the finished hole.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Terminal {
    pub pad_number: String,
    pub center: crate::Point,
    pub shape: TerminalShape,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum TerminalShape {
    RoundLead { diameter_um: u32 },
}

/// A frozen package revision. The owning footprint supplies the stable ID
/// and stores the generated lands, drawings and terminal locations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysicalPackage {
    pub recipe: Recipe,
    pub envelope: Body3d,
    pub terminals: Vec<Terminal>,
}
