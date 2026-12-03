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
    pub extensions: BTreeMap<String, BTreeMap<String, String>>,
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
pub struct OutputJob {
    pub id: Id,
    pub revision: u64,
    pub name: String,
    pub gerber_layers: Vec<String>,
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssemblyOutput {
    PickPlace,
    BillOfMaterials,
}
impl AssemblyOutput {
    fn key(self) -> &'static str {
        match self {
            Self::BillOfMaterials => "bill_of_materials",
            Self::PickPlace => "pick_place",
        }
    }
}
impl OutputJob {
    pub const GERBER_LAYERS: [&'static str; 9] = [
        "top_copper",
        "bottom_copper",
        "top_mask",
        "bottom_mask",
        "top_paste",
        "bottom_paste",
        "bottom_silkscreen",
        "top_silkscreen",
        "board_outline",
    ];

    pub fn valid_layers(layers: &[String]) -> bool {
        layers.len() <= Self::GERBER_LAYERS.len()
            && layers.iter().enumerate().all(|(index, layer)| {
                Self::GERBER_LAYERS.contains(&layer.as_str()) && !layers[..index].contains(layer)
            })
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
