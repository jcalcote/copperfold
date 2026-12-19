use eda_model::{Id, ProjectState};
use std::collections::{HashMap, HashSet};

pub struct Annotation<'a> {
    pub component_id: Id,
    pub current: &'a str,
    pub proposed: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Numbering {
    pub start: u32,
    pub renumber: bool,
    pub columns_first: bool,
}
impl Default for Numbering {
    fn default() -> Self {
        Self {
            start: 1,
            renumber: false,
            columns_first: false,
        }
    }
}
pub fn propose(state: &ProjectState, reset_duplicates: bool) -> Vec<Annotation<'_>> {
    propose_in(state, reset_duplicates, None)
}

pub fn propose_in(
    state: &ProjectState,
    reset_duplicates: bool,
    sheet: Option<Id>,
) -> Vec<Annotation<'_>> {
    plan(state, reset_duplicates, sheet, Numbering::default())
}
pub fn plan(
    state: &ProjectState,
    reset_duplicates: bool,
    sheet: Option<Id>,
    options: Numbering,
) -> Vec<Annotation<'_>> {
    let locked: HashSet<_> = state
        .schematic
        .components
        .iter()
        .filter(|c| c.part_options.lock_designator)
        .map(|c| c.physical_id())
        .collect();
    let eligible: HashSet<_> = state
        .schematic
        .components
        .iter()
        .filter(|c| !locked.contains(&c.physical_id()) && sheet.is_none_or(|s| s == c.sheet_id))
        .map(|c| c.physical_id())
        .collect();
    let mut components: Vec<_> = state.schematic.components.iter().collect();
    let pages: HashMap<_, _> = state
        .schematic
        .sheets
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id, i))
        .collect();
    components.sort_by_key(|c| {
        let p = c.position;
        (
            pages.get(&c.sheet_id).copied(),
            if options.columns_first {
                (p.x, p.y)
            } else {
                (p.y, p.x)
            },
            c.id,
        )
    });
    let mut reserved: HashSet<_> = components
        .iter()
        .filter(|c| c.part_options.lock_designator || !eligible.contains(&c.physical_id()))
        .map(|c| c.designator.trim().to_lowercase())
        .collect();
    reserved.extend(
        state
            .schematic
            .sheets
            .iter()
            .flat_map(|p| &p.symbols)
            .flat_map(|sym| sym.annotations.values())
            .map(|name| name.to_lowercase()),
    );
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
        if options.renumber || unset || !reserved.insert(name.to_lowercase()) && reset_duplicates {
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
        let number = counters
            .entry(prefix.to_lowercase())
            .or_insert(u64::from(options.start.max(1)) - 1);
        let proposed = loop {
            *number += 1;
            let name = format!("{prefix}{number}");
            if reserved.insert(name.to_lowercase()) {
                break name;
            }
        };
        if proposed == c.designator {
            continue;
        }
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

#[cfg(test)]
mod numbering_tests {
    use super::*;
    use crate::{Command, Engine, fixture};
    #[test]
    fn number_by_column_preserve_locked_packages_and_undo() {
        let mut s = fixture::power_io();
        let mut parts = s
            .schematic
            .components
            .iter_mut()
            .filter(|c| c.designator.starts_with('C'));
        let a = parts.next().unwrap();
        let b = parts.next().unwrap();
        let c = parts.next().unwrap();
        a.position = eda_model::Point::new(300, 10);
        b.position = eda_model::Point::new(200, 20);
        c.designator = "C50".into();
        c.part_options.lock_designator = true;
        let first = a.id;
        let second = b.id;
        let opts = Numbering {
            renumber: true,
            start: 50,
            columns_first: true,
        };
        let names = |s: &ProjectState| {
            plan(s, false, None, opts)
                .into_iter()
                .map(|r| (r.component_id, r.proposed))
                .collect::<HashMap<_, _>>()
        };
        let n = names(&s);
        assert_ne!(n[&second], "C50");
        assert!(n[&second] < n[&first]);
        let mut engine = Engine::new(s.clone());
        let tx = engine
            .execute(
                engine.revision(),
                Command::AnnotateSchematic {
                    reset_duplicates: false,
                    numbering: opts,
                    sheet_id: None,
                },
            )
            .unwrap()
            .transaction_id
            .unwrap();
        assert!(names(engine.snapshot()).is_empty());
        engine
            .execute(engine.revision(), Command::Undo { transaction_id: tx })
            .unwrap();
        assert_eq!(
            engine.snapshot().schematic.components,
            s.schematic.components
        );
        let mut split = s
            .schematic
            .components
            .iter_mut()
            .filter(|p| p.id == first || p.id == second);
        let package = Id::new_v4();
        split.next().unwrap().package_id = Some(package);
        let last = split.next().unwrap();
        last.package_id = Some(package);
        last.part_options.lock_designator = true;
        assert!(!names(&s).keys().any(|&id| id == first || id == second));
    }
}
