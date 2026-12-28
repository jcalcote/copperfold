//! Stable sheet and occurrence IDs in project-owned numbering metadata.
use crate::{Id, Manifest};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub const SECTION: &str = "extension.copperfold.numbering";

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Numbering {
    pub automatic: bool,
    pub order: Vec<Id>,
    pub compiled_order: Vec<Id>,
    pub numbers: BTreeMap<Id, String>,
    pub total: Option<String>,
    pub compiled: BTreeMap<Id, String>,
}

pub fn valid(value: &str) -> bool {
    value.chars().count() <= 255
        && !value.contains(['\u{fffe}', '\u{ffff}'])
        && !value.contains(char::is_control)
}

impl Numbering {
    pub fn refresh(&mut self) {
        if self.automatic {
            self.total = Some(self.order.len().to_string());
            self.numbers = self
                .order
                .iter()
                .enumerate()
                .map(|(i, &id)| (id, (i + 1).to_string()))
                .collect();
        }
    }

    pub fn read(m: &Manifest) -> Result<Self, String> {
        let Some(section) = m.extensions.get(SECTION) else {
            return Ok(Self::default());
        };
        let encoded = section.get("data").ok_or("Missing sheet numbering data")?;
        let json: String = serde_json::from_str(encoded).map_err(|e| e.to_string())?;
        let n: Self = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        for ids in [&n.order, &n.compiled_order] {
            let mut seen = HashSet::new();
            if ids.iter().any(|id| id.is_nil() || !seen.insert(id)) {
                return Err("Invalid or repeated sheet numbering ID".into());
            }
        }
        if n.automatic && (!n.numbers.is_empty() || n.total.is_some())
            || n.total
                .as_ref()
                .is_some_and(|t| t.parse::<usize>().is_err())
            || n.numbers
                .iter()
                .chain(&n.compiled)
                .any(|(id, v)| id.is_nil() || !valid(v))
        {
            return Err("Invalid sheet numbering values".into());
        }
        Ok(n)
    }
}
