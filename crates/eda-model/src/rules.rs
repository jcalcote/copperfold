use crate::{Id, Point};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Fatal,
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindingTarget {
    pub document_id: Id,
    pub sheet_id: Id,
    pub object_id: Id,
    pub pin_id: Option<Id>,
    pub name: String,
    pub position: Point,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidthOwner {
    pub row: Id,
    pub set: Option<Id>,
    pub forced: bool,
    pub fingerprint: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// Board-local Width owner and fingerprint of its rule and measured geometry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_owner: Option<WidthOwner>,
    /// Exact measured and required dimensions in picometres (half-nm annuli
    /// included). The existing measured/required fields remain native ticks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimensions_pm: Option<[i64; 2]>,
    /// Shared foil at the diagnostic position, when the objects span several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foil: Option<crate::Layer>,
    /// Stage-specific style or usage constraint. Keep the public diagnostic ID common.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probe_rule: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<FindingTarget>,
    pub rule_id: String,
    pub severity: Severity,
    pub document_id: Id,
    pub object_ids: Vec<Id>,
    pub position: Option<Point>,
    pub measured: Option<i64>,
    pub required: Option<i64>,
    pub explanation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleSettings {
    /// Project routing limits in minimum, preferred, maximum order.
    #[serde(default)]
    pub via_diameter: [Option<i64>; 3],
    #[serde(default)]
    pub via_drill: [Option<i64>; 3],
    pub default_track_width: i64,
    pub preferred_track_width: Option<i64>,
    pub maximum_track_width: Option<i64>,
    pub power_track_width: i64,
    pub copper_clearance: i64,
    pub drill_copper_clearance: i64,
    pub annular_ring: Option<i64>,
    pub minimum_hole: Option<i64>,
    pub maximum_hole: Option<i64>,
    pub top_mask_expansion: Option<i64>,
    pub bottom_mask_expansion: Option<i64>,
    pub top_paste_expansion: Option<i64>,
    pub bottom_paste_expansion: Option<i64>,
    pub silk_mask_clearance: Option<i64>,
    pub silk_clearance: Option<i64>,
    pub silk_text_width: Option<i64>,
    pub mask_sliver: Option<i64>,
    pub hole_clearance: Option<i64>,
    #[serde(default)]
    pub antenna_tolerance: i64,
    pub board_edge_clearance: i64,
}

impl Default for RuleSettings {
    fn default() -> Self {
        use crate::units::{Unit, parse_length};
        let mm = |value| parse_length(value, Unit::Millimeter).expect("fixed rule value");
        Self {
            via_diameter: [None; 3],
            via_drill: [None; 3],
            default_track_width: mm("0.25"),
            preferred_track_width: None,
            maximum_track_width: None,
            power_track_width: mm("0.50"),
            copper_clearance: mm("0.20"),
            drill_copper_clearance: mm("0.25"),
            annular_ring: None,
            minimum_hole: None,
            maximum_hole: None,
            top_mask_expansion: None,
            bottom_mask_expansion: None,
            top_paste_expansion: None,
            bottom_paste_expansion: None,
            silk_mask_clearance: None,
            silk_clearance: None,
            silk_text_width: None,
            mask_sliver: None,
            hole_clearance: None,
            antenna_tolerance: 0,
            board_edge_clearance: mm("0.25"),
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchOrder {
    #[default]
    Largest,
    PadsFirst,
    ViasFirst,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProbeStyle {
    pub min_land: i64,
    pub max_drill: i64,
    pub edge: i64,
    pub grid: i64,
    pub spacing: i64,
    pub exclude_top: bool,
    pub exclude_bottom: bool,
    pub exclude_smd: bool,
    pub exclude_through: bool,
    pub exclude_vias: bool,
    pub search_order: SearchOrder,
}

impl ProbeStyle {
    pub fn valid(self) -> bool {
        [
            self.min_land,
            self.max_drill,
            self.edge,
            self.grid,
            self.spacing,
        ]
        .into_iter()
        .all(|v| v >= 0)
    }
}
