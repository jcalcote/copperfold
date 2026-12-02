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
