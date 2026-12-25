//! Board-owned physical rules. Distances in this API and on disk are micrometres, with nanometre precision.
use crate::Microns;
use crate::{Id, Layer, Pcb};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const OBJECTS: [&str; 5] = ["Track", "Pad", "Via", "Region", "Polygon"];
pub const PAIRS: [&str; 15] = [
    "track_track",
    "track_pad",
    "pad_pad",
    "track_via",
    "pad_via",
    "via_via",
    "track_region",
    "pad_region",
    "via_region",
    "region_region",
    "track_polygon",
    "pad_polygon",
    "via_polygon",
    "region_polygon",
    "polygon_polygon",
];
pub fn pair_name(a: usize, b: usize) -> &'static str {
    let high = a.max(b);
    PAIRS[high * (high + 1) / 2 + a.min(b)]
}

/// Exact decimal distance in micrometres, before applying a rule-specific
/// representability or rounding policy.
pub fn micron_ratio(text: &str, default_unit: &str) -> Option<(u64, u64)> {
    let t = text.trim().to_ascii_lowercase();
    let (number, unit) = ["mm", "mil", "µm", "um", "μm"]
        .into_iter()
        .find_map(|unit| t.strip_suffix(unit).map(|n| (n.trim(), unit)))
        .unwrap_or((&t, default_unit));
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    let fraction = fraction.trim_end_matches('0');
    let digits = whole
        .bytes()
        .chain(fraction.bytes())
        .try_fold(0u64, |n, c| {
            n.checked_mul(10)?
                .checked_add(u64::from(c.is_ascii_digit().then_some(c)? - b'0'))
        })?;
    let tenths = digits.checked_mul(match unit {
        "mm" => 10000,
        "mil" => 254,
        "µm" | "um" | "μm" => 10,
        _ => return None,
    })?;
    let divisor = 10u64.checked_pow(u32::try_from(fraction.len()).ok()?.checked_add(1)?)?;
    Some((tenths, divisor))
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetClass {
    pub name: String,
    pub nets: Vec<Id>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rule {
    /// Imported process floors still apply below a more specific rule.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub manufacturing: bool,
    /// Imported class sizes are targets to fit into custom rule intervals.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub class_default: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub laser: Option<bool>,
    pub name: String,
    pub disabled: bool,
    pub class: Option<String>,
    pub net: Option<Id>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exclude_nets: Vec<Id>,
    pub component: Option<Id>,
    pub layer: Option<Layer>,
    pub width: Option<[Option<Microns>; 3]>,
    pub clearance: Option<Microns>,
    /// Stop at this row across both operands when its clearance matches.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ordered_clearance: bool,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub pair_um: std::collections::BTreeMap<String, Microns>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opposing_net: Option<Id>,
    pub diameter: Option<[Option<Microns>; 3]>,
    pub drill: Option<[Option<Microns>; 3]>,
}
impl Rule {
    /// Only this scope can be reset directly from the per-layer net sheet.
    pub fn local_cell(&self, net: Id, layer: Layer) -> bool {
        !self.disabled
            && self.net == Some(net)
            && self.layer == Some(layer)
            && self.exclude_nets.is_empty()
            && self.class.is_none()
            && self.component.is_none()
            && self.laser.is_none()
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Build {
    #[default]
    Review,
    Standard,
    Reversed,
    ThroughOnly,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// KiCad's minimum through-hole drill excludes laser vias.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mechanical_drill_only: bool,
    pub name: String,
    pub width: Microns,
    pub clearance: Microns,
    pub drill: Microns,
    pub ring: Microns,
    pub build: Build,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClassContribution {
    pub created: bool,
    pub members: Vec<Id>,
    pub added: Vec<Id>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kicad_default: Option<DefaultScope>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub user_classes: std::collections::BTreeMap<String, ClassContribution>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub component_classes: std::collections::BTreeMap<String, Vec<Id>>,
    /// Applies to routed vias only, independently of a general fabrication profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub via_ring_um: Option<Microns>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub import_notes: Vec<String>,
    #[serde(skip_serializing_if = "crate::planning::Plan::empty")]
    pub planning: crate::planning::Plan,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub generated: std::collections::BTreeMap<Id, Id>,
    /// ECO-owned class name to declaration kind and physical hierarchy path.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub generated_classes: std::collections::BTreeMap<String, String>,
    pub classes: Vec<NetClass>,
    pub rules: Vec<Rule>,
    pub profiles: Vec<Profile>,
    pub active: Option<String>,
}
/// Only the source board identities can be in scope for an imported
/// Default predicate. The membership within that scope follows the class
/// settings actually supplied by the current combination of classes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefaultScope {
    pub nets: std::collections::BTreeSet<Id>,
    pub supplied: std::collections::BTreeMap<String, u16>,
}
impl DefaultScope {
    pub const PARAMETERS: [&str; 10] = [
        "clearance",
        "track_width",
        "via_diameter",
        "via_drill",
        "microvia_diameter",
        "microvia_drill",
        "diff_pair_gap",
        "diff_pair_width",
        "bus_width",
        "wire_width",
    ];
    fn inherited(&self, classes: &[NetClass]) -> Vec<Id> {
        let mut coverage = std::collections::BTreeMap::<Id, u16>::new();
        for class in classes {
            if let Some(mask) = self.supplied.get(&class.name) {
                for id in &class.nets {
                    *coverage.entry(*id).or_default() |= *mask;
                }
            }
        }
        self.nets
            .iter()
            .filter(|id| {
                coverage.get(*id).copied().unwrap_or_default().count_ones()
                    < Self::PARAMETERS.len() as u32
            })
            .copied()
            .collect()
    }
}

impl Policy {
    pub fn update_default(&mut self) {
        if let Some(scope) = &self.kicad_default {
            let nets = scope.inherited(&self.classes);
            if let Some(c) = self.classes.iter_mut().find(|c| c.name == "Default") {
                c.nets = nets;
            }
        }
    }
    pub fn empty(&self) -> bool {
        self == &Self::default()
    }
    pub fn profile(&self) -> Option<&Profile> {
        let name = self.active.as_ref()?;
        self.profiles.iter().find(|p| &p.name == name)
    }
    pub fn validate(&self, p: &Pcb) -> Result<(), &'static str> {
        self.planning.validate(p)?;
        if self.via_ring_um.is_some_and(|v| !v.valid()) {
            return Err("Invalid minimum via annular ring");
        }
        let mut names = HashSet::new();
        let valid = |n: &str| {
            !n.is_empty() && n.trim() == n && !n.chars().any(char::is_control) && n.len() <= 128
        };
        let on_board = |id: Id| p.nets.iter().any(|n| n.id == id);
        for c in &self.classes {
            if !valid(&c.name) || !names.insert(c.name.to_lowercase()) {
                return Err("Use distinct, nonempty class names without surrounding spaces");
            }
            let mut members = HashSet::new();
            if c.nets.iter().any(|&n| !on_board(n) || !members.insert(n)) {
                return Err("Class contains a duplicate or missing net");
            }
        }
        if let Some(scope) = &self.kicad_default
            && (scope.nets.iter().any(|id| !on_board(*id))
                || scope.supplied.iter().any(|(name, mask)| {
                    name == "Default"
                        || *mask >= (1 << DefaultScope::PARAMETERS.len())
                        || !self.classes.iter().any(|c| c.name == *name)
                })
                || self
                    .classes
                    .iter()
                    .find(|c| c.name == "Default")
                    .is_none_or(|c| c.nets != scope.inherited(&self.classes)))
        {
            return Err("Invalid inherited KiCad Default membership");
        }
        for (name, owner) in &self.user_classes {
            if self.generated_classes.contains_key(name)
                || !self
                    .classes
                    .iter()
                    .any(|c| &c.name == name && owner.members.iter().all(|i| c.nets.contains(i)))
                || !owner.added.iter().all(|i| owner.members.contains(i))
            {
                return Err("Invalid schematic class membership");
            }
        }
        if self
            .component_classes
            .iter()
            .any(|(name, ids)| !valid(name) || ids.iter().any(Id::is_nil))
        {
            return Err("Invalid component class");
        }
        if self.generated_classes.iter().any(|(name, origin)| {
            origin.trim().is_empty() || !self.classes.iter().any(|c| c.name == *name)
        }) {
            return Err("Missing generated class or schematic origin");
        }
        names.clear();
        for r in &self.rules {
            if !valid(&r.name) || !names.insert(r.name.to_lowercase()) {
                return Err("Use distinct, nonempty rule names without surrounding spaces");
            }
            let mut excluded = HashSet::new();
            if r.exclude_nets
                .iter()
                .any(|&n| !on_board(n) || !excluded.insert(n) || r.net == Some(n))
            {
                return Err(
                    "Excluded nets must exist, be distinct and differ from the selected net",
                );
            }
            if r.net.is_some_and(|n| !on_board(n))
                || r.layer.is_some_and(|l| p.board.mask() & l.bit() == 0)
                || r.component
                    .is_some_and(|id| !p.components.iter().any(|c| c.id == id))
                || r.class
                    .as_ref()
                    .is_some_and(|n| !self.classes.iter().any(|c| &c.name == n))
            {
                return Err("Rule refers to a missing net, class, layer or component");
            }
            if r.pair_um
                .iter()
                .any(|(k, v)| !PAIRS.contains(&k.as_str()) || *v > Microns::MAX)
                || r.opposing_net
                    .is_some_and(|n| !on_board(n) || r.net == Some(n) || r.pair_um.is_empty())
            {
                return Err("Choose a different existing opposing net and valid object clearances");
            }
            if r.pair_um.is_empty()
                && [r.width, r.diameter, r.drill].iter().all(Option::is_none)
                && r.clearance.is_none()
            {
                return Err("Enable at least one physical constraint per rule");
            }
            if r.clearance.is_some_and(|d| d > Microns::MAX)
                || [r.width, r.diameter, r.drill]
                    .into_iter()
                    .flatten()
                    .any(|range| {
                        range.iter().all(Option::is_none)
                            || range.iter().flatten().any(|v| !v.valid())
                            || !range.into_iter().flatten().is_sorted()
                    })
            {
                return Err(
                    "Use positive dimensions with minimum ≤ preferred ≤ maximum, up to 100000 µm",
                );
            }
            if let (Some(d), Some(h)) = (r.diameter, r.drill)
                && d.into_iter()
                    .zip(h)
                    .any(|(a, b)| a.zip(b).is_some_and(|(a, b)| a <= b))
            {
                return Err("Via diameter must exceed drill size in each mode");
            }
        }
        names.clear();
        for f in &self.profiles {
            if !valid(&f.name)
                || !names.insert(f.name.to_lowercase())
                || [f.width, f.clearance, f.drill, f.ring]
                    .iter()
                    .any(|n| !n.valid())
            {
                return Err(
                    "Use distinct profile names and positive manufacturing limits up to 100000 µm",
                );
            }
        }
        if self.active.is_some() && self.profile().is_none() {
            return Err("Select an existing fabrication profile");
        }
        Ok(())
    }
}
impl Policy {
    pub fn has_limit(&self, id: &str) -> bool {
        match id {
            "DRC_PROCESS_OPENING" | "DRC_PASTE_BRIDGE" => return self.planning.check_apertures,
            "DRC_THERMAL_SPOKES" => return self.planning.check_thermals,
            "DRC_UNCONNECTED_PIN" => return self.planning.check_unassigned,
            "DRC_DAISY_STUB" => {
                return self.planning.nets.values().any(|i| i.max_stub_um.is_some());
            }
            "DRC_ACUTE_ANGLE" => return self.planning.min_angle_deg.is_some(),
            "DRC_SMD_TO_PLANE" => return self.planning.max_plane_um.is_some(),
            _ => {}
        }
        if id == "DRC_ANNULAR_RING" {
            return self.via_ring_um.is_some();
        }
        self.rules.iter().any(|r| {
            !r.disabled
                && match id {
                    "DRC_ROUTING_VIA_STYLE" => [r.diameter, r.drill]
                        .into_iter()
                        .flatten()
                        .any(|v| v[0].is_some() || v[2].is_some()),
                    "DRC_TRACK_WIDTH_MAX" => r.width.is_some_and(|v| v[2].is_some()),
                    _ => false,
                }
        })
    }
}
