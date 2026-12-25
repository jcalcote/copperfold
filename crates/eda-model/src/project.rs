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
    ActiveBom,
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
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attachments: BTreeMap<Id, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub display_order: Vec<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub addition_order: Vec<Id>,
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
    /// Explicit refit of a base Not Fitted occurrence.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refit: bool,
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

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_bom: Option<crate::bom::Document>,
    #[serde(default, skip_serializing_if = "Schematic::inactive")]
    pub schematic: Schematic,
    #[serde(default, skip_serializing_if = "Pcb::inactive")]
    pub pcb: Pcb,
    #[serde(default, skip_serializing_if = "SymbolLibrary::inactive")]
    pub symbols: SymbolLibrary,
    #[serde(default, skip_serializing_if = "FootprintLibrary::inactive")]
    pub footprints: FootprintLibrary,
    #[serde(default, skip_serializing_if = "OutputJob::inactive")]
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

    pub fn remove_job_output(&mut self, output: AssemblyOutput) {
        self.set_assembly_enabled(output, false);
        if let Some(section) = self.extensions.get_mut("extension.outputs") {
            section.remove(output.key());
            if section.is_empty() {
                self.extensions.remove("extension.outputs");
            }
        }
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

impl Schematic {
    fn inactive(&self) -> bool {
        self.id.is_nil()
    }
}

impl SymbolLibrary {
    fn inactive(&self) -> bool {
        self.id.is_nil()
    }
}

impl FootprintLibrary {
    fn inactive(&self) -> bool {
        self.id.is_nil()
    }
}

impl Pcb {
    fn inactive(&self) -> bool {
        self.id.is_nil()
    }
}

impl OutputJob {
    fn inactive(&self) -> bool {
        self.id.is_nil()
    }
}

impl Manifest {
    /// Legacy manifests contain no chronology. Freeze this approximation
    /// before changing membership or moving the first row.
    pub fn project_order(&self) -> Vec<Id> {
        let mut rest: std::collections::BTreeSet<_> = self
            .documents
            .iter()
            .map(|d| d.id)
            .chain(self.attachments.keys().copied())
            .collect();
        let mut order = self.addition_order.clone();
        for id in &order {
            rest.remove(id);
        }
        order.extend(
            self.display_order
                .iter()
                .copied()
                .filter(|id| rest.remove(id)),
        );
        order.extend(rest);
        order
    }
    pub fn freeze_order(&mut self) {
        self.addition_order = self.project_order();
    }

    /// Keep panel order independent of drawing output and hierarchy order.
    pub fn sync_display_order(&mut self) {
        let mut ids: std::collections::HashSet<_> = self
            .documents
            .iter()
            .map(|d| d.id)
            .chain(self.attachments.keys().copied())
            .collect();
        self.addition_order.retain(|id| ids.contains(id));
        self.display_order.retain(|id| ids.remove(id));
        self.display_order.extend(
            self.documents
                .iter()
                .map(|d| d.id)
                .chain(self.attachments.keys().copied())
                .filter(|id| ids.contains(id)),
        );
        self.freeze_order();
    }

    pub fn has(&self, kind: DocumentKind) -> bool {
        self.documents.iter().any(|d| d.kind == kind)
    }
    pub fn require(&self, kinds: &[DocumentKind]) -> Result<(), String> {
        for &k in kinds {
            if !self.has(k) {
                return Err(format!(
                    "Add {} to this project first.",
                    match k {
                        DocumentKind::ActiveBom => "an ActiveBOM Document",
                        DocumentKind::Pcb => "a PCB",
                        DocumentKind::Schematic => "a schematic",
                        DocumentKind::OutputJob => "an Output Job File",
                        _ => "a schematic or PCB",
                    }
                ));
            }
        }
        Ok(())
    }
    /// Name comparison is independent of how wire vertices make contact.
    pub fn exact_names(&self) -> bool {
        self.extensions
            .get("extension.schematic_connectivity")
            .and_then(|e| e.get("mode"))
            .is_some_and(|v| v == "2" || v == "3")
    }
    pub fn signal_key(&self, name: &str) -> String {
        if self.exact_names() {
            name.to_owned()
        } else {
            name.to_lowercase()
        }
    }
    pub fn automatic_root(&self) -> Option<Id> {
        serde_json::from_str(self.extensions.get("extension.automatic")?.get("primary")?).ok()
    }
    pub fn set_automatic(&mut self, id: Option<Id>) {
        self.extensions.remove("extension.automatic");
        if let Some(id) = id {
            self.extensions.insert(
                "extension.automatic".into(),
                BTreeMap::from([("primary".into(), format!("\"{id}\""))]),
            );
        }
    }
    const MEMBERSHIP: &str = "extension.copperfold_membership";
    fn absence(&self) -> Option<BTreeMap<String, String>> {
        use DocumentKind::*;
        let absent = [Schematic, Pcb, SymbolLibrary, FootprintLibrary, OutputJob]
            .into_iter()
            .filter(|&k| !self.has(k))
            .map(|k| format!("{k:?}"))
            .collect::<Vec<_>>();
        (!absent.is_empty()).then(|| {
            BTreeMap::from([
                ("version".into(), "1".into()),
                ("absent".into(), format!("\"{}\"", absent.join(","))),
            ])
        })
    }
    pub fn update_membership(&mut self) {
        self.addition_order.retain(|id| {
            self.documents.iter().any(|d| d.id == *id) || self.attachments.contains_key(id)
        });
        if let Some(entries) = self.absence() {
            self.extensions.insert(Self::MEMBERSHIP.into(), entries);
        } else {
            self.extensions.remove(Self::MEMBERSHIP);
        }
    }
    pub fn valid_membership(&self) -> bool {
        use DocumentKind::*;
        let resources = self.has(Schematic) || self.has(Pcb);
        self.extensions.get(Self::MEMBERSHIP) == self.absence().as_ref()
            && (!self.has(Drawing) || self.has(Pcb))
            && (!resources || self.has(SymbolLibrary))
            && self.has(SymbolLibrary) == self.has(FootprintLibrary)
            && !self.documents.iter().any(|d| d.id.is_nil())
    }
}

impl Manifest {
    const FLOW: &str = "extension.constraint_flow";
    pub fn managed(&self) -> Option<bool> {
        self.extensions
            .get(Self::FLOW)
            .map(|s| s.get("mode").is_some_and(|v| v == "\"managed\""))
    }
    pub fn workflow(&self) -> &'static str {
        match self.managed() {
            Some(true) => "Constraint Manager",
            Some(false) => "Rules",
            None => "Legacy (mixed)",
        }
    }
    pub fn set_workflow(&mut self, managed: bool) {
        self.extensions
            .entry(Self::FLOW.into())
            .or_default()
            .insert(
                "mode".into(),
                if managed { "\"managed\"" } else { "\"rules\"" }.into(),
            );
    }
    pub fn constraints_saved(&self) -> bool {
        self.extensions
            .get(Self::FLOW)
            .is_some_and(|s| s.contains_key("saved"))
            || !self.constraints.is_empty()
    }
    pub fn mark_constraints_saved(&mut self) {
        if let Some(s) = self.extensions.get_mut(Self::FLOW) {
            s.insert("saved".into(), "1".into());
        }
    }
    pub fn valid_workflow(&self) -> bool {
        self.extensions.get(Self::FLOW).is_none_or(|s| {
            s.get("mode")
                .is_some_and(|v| matches!(v.as_str(), "\"managed\"" | "\"rules\""))
        })
    }
}

/// One source declaration, independent of how often the sheet is placed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BusAlias {
    pub owner: String,
    pub name: String,
    pub members: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BusOptions {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub user_nets: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub user_components: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ignore_nets: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ignore_components: bool,
    pub aliases: Vec<BusAlias>,
    pub buses: bool,
    pub sections: bool,
    pub harnesses: bool,
}

impl Manifest {
    pub fn bus_options(&self) -> BusOptions {
        self.extensions
            .get("extension.buses")
            .and_then(|s| s.get("settings"))
            .and_then(|s| serde_json::from_str::<String>(s).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn set_bus_options(&mut self, options: &BusOptions) {
        let data = serde_json::to_string(options).expect("serializable bus settings");
        self.extensions
            .entry("extension.buses".into())
            .or_default()
            .insert("settings".into(), serde_json::to_string(&data).unwrap());
    }
}
