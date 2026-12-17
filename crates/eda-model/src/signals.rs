//! Electrical intent lives on schematic drawings. PCB pairing uses stable physical net IDs.
use crate::{Id, Layer};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Directive {
    pub name: String,
    pub positive: Id,
    pub negative: Id,
    #[serde(default)]
    pub class: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    pub name: String,
    pub positive: Id,
    pub negative: Id,
    #[serde(default)]
    pub class: String,
    #[serde(default)]
    pub schematic: bool,
}
impl Pair {
    pub fn nets(&self) -> [Id; 2] {
        [self.positive, self.negative]
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Rule {
    pub name: String,
    pub pair: String,
    pub class: String,
    pub net_class: String,
    pub layer: Option<Layer>,
    pub width_um: Option<u32>,
    pub min_width_um: Option<u32>,
    pub max_width_um: Option<u32>,
    pub gap_um: Option<u32>,
    pub min_gap_um: Option<u32>,
    pub max_gap_um: Option<u32>,
    pub uncoupled_um: Option<u32>,
    pub skew_um: Option<u32>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Plan {
    pub pairs: Vec<Pair>,
    pub rules: Vec<Rule>,
}
impl Plan {
    pub fn empty(&self) -> bool {
        self.pairs.is_empty() && self.rules.is_empty()
    }
}
