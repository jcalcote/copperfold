//! Project-owned engineering associations and observations. No provider credentials.
use crate::{Id, schematic::GenericRatings};
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Offer {
    pub supplier: String,
    pub order_code: String,
    pub packing: String,
    pub stock: Option<u32>,
    pub minimum: u32,
    pub multiple: u32,
    pub currency: String,
    pub unit_micros: Option<u64>,
    pub observed: String,
    pub source: String,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lifecycle {
    #[default]
    Unknown,
    Active,
    Nrnd,
    Obsolete,
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ManufacturerPart {
    pub manufacturer: String,
    pub mpn: String,
    pub document: String,
    pub revision: String,
    pub page: String,
    pub lifecycle: Lifecycle,
    pub value: String,
    pub ratings: GenericRatings,
    pub package: String,
    pub pin_map_checked: bool,
    pub fit_checked: bool,
    pub notes: String,
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Choice {
    pub part: ManufacturerPart,
    pub project_only: bool,
    pub offers: Vec<Offer>,
    /// Digest of reviewed engineering inputs. Never accepted from a draft.
    pub approval: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Solutions {
    pub id: Id,
    pub revision: u64,
    pub choices: Vec<Choice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionRef {
    pub family_id: Id,
    pub number: u32,
    pub digest: String,
}
