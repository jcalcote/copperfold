//! ActiveBOM files own presentation and production quantity only.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub id: crate::Id,
    pub revision: u64,
    pub format_version: u16,
    pub settings: Settings,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub quantity: u32,
    pub show_not_fitted: bool,
    pub current: Layout,
    pub sets: Vec<Set>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Set {
    pub name: String,
    pub layout: Layout,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub columns: Vec<Column>,
    pub sort: Vec<Sort>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sort {
    pub key: Key,
    pub descending: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Column {
    pub key: Key,
    pub visible: bool,
    pub width: u16,
    pub alias: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Key {
    Designators,
    Value,
    Footprint,
    Qty,
    MPN,
    Supplier,
    Order,
    Cost,
    Checks,
    Fitted,
}
impl Key {
    pub const ALL: [Self; 10] = [
        Self::Designators,
        Self::Value,
        Self::Footprint,
        Self::Qty,
        Self::MPN,
        Self::Supplier,
        Self::Order,
        Self::Cost,
        Self::Checks,
        Self::Fitted,
    ];
}
impl Column {
    pub fn title(&self) -> String {
        if self.alias.is_empty() {
            format!("{:?}", self.key)
        } else {
            self.alias.clone()
        }
    }
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            quantity: 1,
            show_not_fitted: true,
            current: Layout {
                columns: Key::ALL
                    .into_iter()
                    .map(|key| Column {
                        key,
                        visible: true,
                        width: match key {
                            Key::Designators | Key::Footprint | Key::MPN => 120,
                            Key::Qty | Key::Order | Key::Checks | Key::Fitted => 66,
                            _ => 88,
                        },
                        alias: String::new(),
                    })
                    .collect(),
                sort: vec![],
            },
            sets: vec![],
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        let safe = |s: &str| {
            s.len() <= 100
                && (s.is_empty() || !s.trim().is_empty())
                && !s.chars().any(char::is_control)
                && !s.contains(['/', '\\', ':'])
        };
        if !(1..=1_000_000).contains(&self.quantity) {
            return Err("Production Quantity must be 1 to 1,000,000".into());
        }
        if self.sets.len() > 100 {
            return Err("Maximum 100 BOM Sets".into());
        }
        for (i, set) in self.sets.iter().enumerate() {
            if set.name.trim() != set.name
                || !safe(&set.name)
                || set.name.is_empty()
                || self.sets[..i]
                    .iter()
                    .any(|s| s.name.to_lowercase() == set.name.to_lowercase())
            {
                return Err(
                    "Enter a unique, non-empty BOM Set name without path characters".into(),
                );
            }
        }
        for l in std::iter::once(&self.current).chain(self.sets.iter().map(|s| &s.layout)) {
            if l.columns.len() != Key::ALL.len()
                || l.sort.len() > Key::ALL.len()
                || Key::ALL.iter().any(|&k| {
                    l.columns.iter().filter(|c| c.key == k).count() != 1
                        || l.sort.iter().filter(|c| c.key == k).count() > 1
                })
            {
                return Err("Invalid ActiveBOM columns or sorting".into());
            }
            for (i, c) in l.columns.iter().enumerate() {
                if !(48..=1200).contains(&c.width) || (c.key == Key::Designators && !c.visible) {
                    return Err("Keep Designators visible and widths within 48–1200".into());
                }
                if !safe(&c.alias)
                    || l.columns[..i]
                        .iter()
                        .any(|other| other.title().to_lowercase() == c.title().to_lowercase())
                {
                    return Err("Use unique column names without path characters".into());
                }
            }
        }
        Ok(())
    }
}
