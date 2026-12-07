use eda_model::{Id, ProjectState};
use std::collections::{HashMap, HashSet};

pub struct Annotation<'a> {
    pub component_id: Id,
    pub current: &'a str,
    pub proposed: String,
}

pub fn propose(state: &ProjectState, reset_duplicates: bool) -> Vec<Annotation<'_>> {
    propose_in(state, reset_duplicates, None)
}

pub fn propose_in(
    state: &ProjectState,
    reset_duplicates: bool,
    sheet: Option<Id>,
) -> Vec<Annotation<'_>> {
    let eligible: HashSet<_> = state
        .schematic
        .components
        .iter()
        .filter(|c| sheet.is_none_or(|s| s == c.sheet_id))
        .map(|c| c.physical_id())
        .collect();
    let mut components: Vec<_> = state.schematic.components.iter().collect();
    components.sort_by_key(|c| (c.sheet_id, c.position.y, c.position.x, c.id));
    let mut reserved: HashSet<_> = components
        .iter()
        .filter(|c| c.part_options.lock_designator || !eligible.contains(&c.physical_id()))
        .map(|c| c.designator.trim().to_lowercase())
        .collect();
    let mut pending = Vec::new();
    let mut physical = HashSet::new();
    for c in components
        .into_iter()
        .filter(|c| physical.insert(c.physical_id()))
    {
        let name = c.designator.trim();
        let unset = name.is_empty() || name.ends_with('?');
        if c.part_options.lock_designator || !eligible.contains(&c.physical_id()) {
            reserved.insert(name.to_lowercase());
            continue;
        }
        if unset || !reserved.insert(name.to_lowercase()) && reset_duplicates {
            pending.push(c);
        }
    }
    let mut result = Vec::new();
    let mut counters = HashMap::new();
    for c in pending {
        let prefix = c
            .designator
            .trim()
            .trim_end_matches(|c: char| c.is_ascii_digit() || c == '?');
        let prefix = if prefix.is_empty() {
            state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == c.symbol_id)
                .and_then(|s| s.import.as_ref())
                .map_or("U", |o| o.prefix.as_str())
        } else {
            prefix
        };
        let number = counters.entry(prefix.to_lowercase()).or_insert(0_usize);
        let proposed = loop {
            *number += 1;
            let name = format!("{prefix}{number}");
            if reserved.insert(name.to_lowercase()) {
                break name;
            }
        };
        result.push(Annotation {
            component_id: c.id,
            current: &c.designator,
            proposed,
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reserves_existing_numbers_and_only_resets_duplicates_on_request() {
        let mut state = crate::fixture::power_io();
        for part in &mut state.schematic.components {
            if part.designator == "C2" {
                part.designator = "c1".into();
            }
            if part.designator == "C3" {
                part.designator = "C?".into();
            }
        }
        assert_eq!(propose(&state, false).len(), 1);
        let mut names: Vec<_> = propose(&state, true)
            .into_iter()
            .map(|r| r.proposed.to_lowercase())
            .collect();
        names.sort();
        assert_eq!(names, ["c2", "c3"]);
    }
}
