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
    RadialCan(Box<RadialCan>),
    Pattern(Pattern),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub enum Lands {
    /// Explicit copper dimensions. Span is measured between opposing land centers.
    Surface {
        span_um: u32,
        length_um: u32,
        width_um: u32,
        exposed_um: u32,
    },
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
    /// Optional automatic sizing. Keep the original manual land dimensions
    /// and courtyard available when returning to manual mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calculation: Option<Calculation>,
    /// Omitted on legacy and envelope-only variants.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<GeneratedBody>,
    pub courtyard_um: u32,
    pub silk_clearance_um: u32,
}
impl Recipe {
    pub fn radial(diameter: u32, height: u32) -> Self {
        Self::new(
            "Radial".into(),
            Housing::RadialCan(Box::new(RadialCan {
                diameter: Dimension::nominal(diameter),
                height: Dimension::nominal(height),
                standoff: Dimension::nominal(0),
                pitch: Dimension::nominal(5000),
                lead: Dimension::nominal(600),
                positive_right: false,
            })),
            Lands::Calculated {
                diametral_allowance_um: 300,
                annular_ring_um: 400,
            },
        )
    }
    pub fn new(designation: String, housing: Housing, lands: Lands) -> Self {
        Self {
            generator: 1,
            designation,
            revision: "1".into(),
            source: Source::default(),
            housing,
            lands,
            calculation: None,
            body: None,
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
    FlatLead { width_um: u32, thickness_um: u32 },
    Contact { width_um: u32, depth_um: u32 },
}

/// A frozen package revision. The owning footprint supplies the stable ID
/// and stores the generated lands, drawings and terminal locations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysicalPackage {
    pub recipe: Recipe,
    pub envelope: Body3d,
    pub terminals: Vec<Terminal>,
}

/// The dimension set is checked against the package kind before use. Keys are
/// ordered so JSON field order cannot affect a regenerated variant's identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pattern {
    pub kind: Kind,
    /// Perimeter pins only. The exposed pad is numbered pins + 1.
    pub pins: u16,
    pub dimensions: std::collections::BTreeMap<Measure, Dimension>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Axial,
    AxialDiode,
    Film,
    Chip,
    Terminal,
    Dip,
    Soic,
    Qfn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Measure {
    Width,
    Depth,
    Diameter,
    Height,
    Standoff,
    Pitch,
    Span,
    OuterSpan,
    Lead,
    Thickness,
    ContactLength,
    Front,
    Exposed,
}
impl Measure {
    pub fn label(self) -> &'static str {
        use Measure::*;
        match self {
            Width => "Body X",
            Depth => "Body Y",
            Diameter => "Body diameter",
            Height => "Body height",
            Standoff => "Standoff",
            Pitch => "Pin pitch",
            Span => "Terminal span",
            OuterSpan => "Tip-to-tip span",
            Lead => "Lead width / Ø",
            Thickness => "Lead thickness",
            ContactLength => "Contact length",
            Front => "Row to front",
            Exposed => "Exposed side",
        }
    }
}

impl TerminalShape {
    /// Minimum circumscribed diameter before adding diametral allowance.
    pub fn lead_diameter(&self) -> Option<u32> {
        match *self {
            Self::RoundLead { diameter_um } => Some(diameter_um),
            Self::FlatLead {
                width_um,
                thickness_um,
            } => Some((width_um as f64).hypot(thickness_um as f64).ceil() as u32),
            Self::Contact { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Density {
    Most,
    #[default]
    Nominal,
    Least,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandSize {
    pub span_um: u32,
    pub length_um: u32,
    pub width_um: u32,
    pub courtyard_um: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Calculation {
    pub density: Density,
    pub fabrication_um: u32,
    pub placement_um: u32,
    pub override_size: Option<LandSize>,
}

impl Default for Calculation {
    fn default() -> Self {
        Self {
            density: Density::Nominal,
            fabrication_um: 100,
            placement_um: 100,
            override_size: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeneratedBody {
    /// Through-hole lead length below the mounting face, including the board.
    pub below_face_um: u32,
}
