//! Number declarations belong to a package. Discrete Jumper IDs are per land.
use crate::Id;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connections {
    pub duplicates: Option<bool>,
    pub groups: Option<Vec<Vec<String>>>,
}
impl Connections {
    pub fn absent(&self) -> bool {
        self.duplicates.is_none() && self.groups.is_none()
    }
    pub fn inherit(&self, base: &Self) -> Self {
        Self {
            duplicates: self.duplicates.or(base.duplicates),
            groups: self.groups.clone().or_else(|| base.groups.clone()),
        }
    }
    /// Preserve the source rows. Build their transitive closure only
    /// after validating each member against this package's contacts.
    pub fn normalize(&mut self) {
        if let Some(rows) = &mut self.groups {
            for row in rows {
                let mut seen = BTreeSet::new();
                row.retain(|n| seen.insert(n.clone()));
            }
        }
    }
    pub fn resolve<'a, T: Copy>(
        &self,
        contacts: impl IntoIterator<Item = (&'a str, T)>,
    ) -> (Vec<Vec<T>>, Vec<String>) {
        let mut links = vec![];
        let mut issues = vec![];
        if self.absent() {
            return (links, issues);
        }
        let mut by_number = BTreeMap::<_, Vec<_>>::new();
        for (number, id) in contacts {
            if !number.trim().is_empty() {
                by_number.entry(number).or_default().push(id);
            }
        }
        let mut neighbors = BTreeMap::<&str, Vec<&str>>::new();
        for group in self.groups.iter().flatten() {
            let distinct: BTreeSet<_> = group.iter().map(String::as_str).collect();
            if distinct.len() < 2 || distinct.iter().any(|n| !by_number.contains_key(n)) {
                issues.push(format!("Invalid internal connection {group:?}. Use at least two distinct existing numbers."));
                continue;
            }
            let a = group[0].as_str();
            for n in distinct {
                neighbors.entry(a).or_default().push(n);
                neighbors.entry(n).or_default().push(a);
            }
        }
        let mut seen = BTreeSet::new();
        for &start in by_number.keys() {
            if !seen.insert(start) {
                continue;
            }
            let mut members = by_number[start].clone();
            if !neighbors.contains_key(start) && self.duplicates != Some(true) {
                continue;
            }
            let mut stack = vec![start];
            while let Some(n) = stack.pop() {
                for &other in neighbors.get(n).into_iter().flatten() {
                    if seen.insert(other) {
                        members.extend_from_slice(&by_number[other]);
                        stack.push(other);
                    }
                }
            }
            if members.len() > 1 {
                links.push(members);
            }
        }
        (links, issues)
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardConnections {
    #[serde(default)]
    pub source_board: bool,
    pub local: Connections,
    /// Snapshot at transfer. Symbol edits require an ECO.
    pub from_symbol: Connections,
    pub discrete: bool,
    pub comment: Option<String>,
    /// Explicit IDs (including zero) keyed by footprint land identity.
    pub jumpers: BTreeMap<Id, u16>,
    pub hidden: std::collections::BTreeSet<u16>,
}
impl BoardConnections {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
}
