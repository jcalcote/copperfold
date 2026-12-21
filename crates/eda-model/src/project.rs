use crate::schematic::{FootprintLibrary, SymbolLibrary};
use crate::{Id, Pcb, Schematic};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKind {
    Schematic,
    Pcb,
    SymbolLibrary,
    FootprintLibrary,
    OutputJob,
    Drawing,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentRef {
    pub id: Id,
    pub kind: DocumentKind,
    pub path: String,
    pub format_version: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub id: Id,
    pub name: String,
    pub format_version: u16,
    pub revision: u64,
    pub documents: Vec<DocumentRef>,
    pub constraints: Vec<Constraint>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variants: BTreeMap<Id, AssemblyVariant>,
    pub extensions: BTreeMap<String, BTreeMap<String, String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssemblyVariant {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub vary_paste: bool,
    pub parts: BTreeMap<Id, PartVariation>,
}

impl AssemblyVariant {
    pub fn valid_name(name: &str) -> bool {
        !name.is_empty()
            && name.trim() == name
            && !name.chars().any(char::is_control)
            && !["Base design", "[No Variations]"]
                .iter()
                .any(|base| name.eq_ignore_ascii_case(base))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartVariation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alternate: Option<Alternate>,
    pub not_fitted: bool,
    pub comment: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Constraint {
    pub id: Id,
    pub rule_id: String,
    pub scope_kind: String,
    pub scope_id: Id,
    pub value: String,
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputJob {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<crate::outputs::Layout>,
    pub id: Id,
    pub revision: u64,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registration: Option<crate::outputs::Registration>,
    pub gerber_layers: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_id: Option<Id>,
    pub drill_enabled: bool,
    pub drc_enabled: bool,
    pub extensions: BTreeMap<String, BTreeMap<String, String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectState {
    pub manifest: Manifest,
    pub schematic: Schematic,
    pub pcb: Pcb,
    pub symbols: SymbolLibrary,
    pub footprints: FootprintLibrary,
    pub output_job: OutputJob,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub drawings: BTreeMap<Id, DrawingFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawingFile {
    pub id: Id,
    pub revision: u64,
    pub content: serde_json::Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssemblyOutput {
    FabricationTestpoints,
    AssemblyTestpoints,
    PickPlace,
    BillOfMaterials,
    BomNotFitted,
    ConsolidatedBom,
    VariantReport,
    PlacementCenters,
    PlacementPadOne,
    PlacementMils,
    FlipBottomY,
    AssemblyDrawings,
}
impl AssemblyOutput {
    pub fn is_job_output(self) -> bool {
        matches!(
            self,
            Self::FabricationTestpoints
                | Self::AssemblyTestpoints
                | Self::AssemblyDrawings
                | Self::PickPlace
                | Self::BillOfMaterials
                | Self::ConsolidatedBom
                | Self::VariantReport
        )
    }

    fn key(self) -> &'static str {
        match self {
            Self::BillOfMaterials => "bill_of_materials",
            Self::BomNotFitted => "bom_not_fitted",
            Self::ConsolidatedBom => "consolidated_bom",
            Self::PlacementCenters => "placement_centers",
            Self::PlacementPadOne => "placement_pad_one",
            Self::PlacementMils => "placement_mils",
            Self::AssemblyDrawings => "assembly_drawings",
            Self::FlipBottomY => "flip_bottom_y",
            Self::VariantReport => "variant_report",
            Self::FabricationTestpoints => "fabrication_testpoints",
            Self::AssemblyTestpoints => "assembly_testpoints",
            Self::PickPlace => "pick_place",
        }
    }
}
impl OutputJob {
    pub const GERBER_LAYERS: [&'static str; 10] = [
        "top_copper",
        "bottom_copper",
        "top_mask",
        "bottom_mask",
        "top_paste",
        "bottom_paste",
        "bottom_silkscreen",
        "top_silkscreen",
        "board_outline",
        "mechanical_1",
    ];

    pub fn valid_layers(layers: &[String]) -> bool {
        layers.len() <= Self::GERBER_LAYERS.len() + 62
            && layers.iter().enumerate().all(|(index, layer)| {
                (Self::GERBER_LAYERS.contains(&layer.as_str())
                    || crate::Layer::from_plot(layer).is_some())
                    && !layers[..index].contains(layer)
            })
    }

    pub fn has_job_output(&self, output: AssemblyOutput) -> bool {
        self.assembly_enabled(output)
            || self
                .extensions
                .get("extension.outputs")
                .is_some_and(|entries| entries.contains_key(output.key()))
    }

    pub fn add_job_output(&mut self, output: AssemblyOutput) {
        self.extensions
            .entry("extension.outputs".into())
            .or_default()
            .insert(output.key().into(), "1".into());
    }

    pub fn assembly_enabled(&self, output: AssemblyOutput) -> bool {
        self.extensions
            .get("extension.assembly")
            .and_then(|s| s.get(output.key()))
            .is_some_and(|s| s == "1")
    }
    pub fn set_assembly_enabled(&mut self, output: AssemblyOutput, enabled: bool) {
        if enabled {
            self.extensions
                .entry("extension.assembly".into())
                .or_default()
                .insert(output.key().into(), "1".into());
        } else if let Some(section) = self.extensions.get_mut("extension.assembly") {
            section.remove(output.key());
            if section.is_empty() {
                self.extensions.remove("extension.assembly");
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FabricationOutput {
    DrillDrawingTop,
    DrillDrawingBottom,
    DrillGuide,
    DrillCoordinates,
    DrillImperial,
    DrillTrueSize,
    HidePlated,
    HideNonplated,
    TestCoverage,
    IpcNetlist,
    OmitUnconnected,
}
impl FabricationOutput {
    pub fn key(self) -> &'static str {
        match self {
            Self::DrillDrawingTop => "drill_drawing_top",
            Self::DrillDrawingBottom => "drill_drawing_bottom",
            Self::DrillGuide => "drill_guide",
            Self::DrillCoordinates => "drill_coordinates",
            Self::DrillImperial => "drill_imperial",
            Self::DrillTrueSize => "drill_true_size",
            Self::HidePlated => "hide_plated",
            Self::HideNonplated => "hide_nonplated",
            Self::TestCoverage => "test_coverage",
            Self::IpcNetlist => "ipc_netlist",
            Self::OmitUnconnected => "omit_unconnected",
        }
    }
}
impl OutputJob {
    pub fn fabrication_enabled(&self, key: FabricationOutput) -> bool {
        self.extensions
            .get("extension.fabrication")
            .and_then(|s| s.get(key.key()))
            .is_some_and(|s| s == "1")
    }
    pub fn set_fabrication_enabled(&mut self, key: FabricationOutput, enabled: bool) {
        if enabled {
            self.extensions
                .entry("extension.fabrication".into())
                .or_default()
                .insert(key.key().into(), "1".into());
        } else if let Some(s) = self.extensions.get_mut("extension.fabrication") {
            s.remove(key.key());
            if s.is_empty() {
                self.extensions.remove("extension.fabrication");
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Alternate {
    pub design: Id,
    pub manufacturer: String,
    pub mpn: String,
    pub source: String,
}
