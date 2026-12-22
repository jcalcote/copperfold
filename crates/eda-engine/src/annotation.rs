use eda_model::{Id, ProjectState};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Review {
    pub numbering: Numbering,
    pub duplicates: bool,
    pub upward: bool,
    pub designator: bool,
    pub starts: BTreeMap<Id, u32>,
    pub selected: Option<BTreeSet<Id>>,
    pub locks: BTreeMap<Id, (bool, bool)>,
    pub pack: bool,
    pub per_sheet: bool,
    pub replace: bool,
    pub strict: bool,
}
impl Review {
    pub fn includes(&self, c: &eda_model::Component) -> bool {
        self.starts.contains_key(&c.sheet_id)
            && self.selected.as_ref().is_none_or(|ids| ids.contains(&c.id))
    }
    pub fn eligible(&self, s: &ProjectState) -> HashSet<Id> {
        let blocked: HashSet<_> = s
            .schematic
            .components
            .iter()
            .filter(|c| !self.includes(c) || c.part_options.locked)
            .map(|c| c.physical_id())
            .collect();
        s.schematic
            .components
            .iter()
            .map(|c| c.physical_id())
            .filter(|id| !blocked.contains(id))
            .collect()
    }
    pub fn reference(&self, s: &ProjectState, c: &eda_model::Component) -> (i128, i128) {
        let pos = |p: eda_model::Point| {
            let q = crate::geometry::rotate(p, c.rotation, c.mirrored);
            (
                i128::from(q.x) + i128::from(c.position.x),
                i128::from(q.y) + i128::from(c.position.y),
            )
        };
        if self.designator
            && let Some(offset) = c.part_options.designator_offset
        {
            return pos(offset);
        }
        let Some(sym) = s.symbols.symbols.iter().find(|v| v.id == c.symbol_id) else {
            return pos(Default::default());
        };
        let corners = crate::alignment::symbol_body_corners(sym).map(pos);
        let xs = corners.map(|p| p.0);
        let ys = corners.map(|p| p.1);
        let x = *xs.iter().min().unwrap();
        let y = *ys.iter().min().unwrap();
        if self.designator {
            (x, y)
        } else {
            (
                (x + xs.iter().max().unwrap()) / 2,
                (y + ys.iter().max().unwrap()) / 2,
            )
        }
    }
    pub fn preview(&self, s: &ProjectState) -> Result<ProjectState, crate::EngineError> {
        let mut next = s.clone();
        self.apply(&mut next)?;
        Ok(next)
    }
    pub(crate) fn apply(&self, s: &mut ProjectState) -> Result<Vec<Id>, crate::EngineError> {
        use crate::EngineError;
        if self.starts.is_empty()
            || self
                .starts
                .iter()
                .any(|(id, start)| *start == 0 || !s.schematic.sheets.iter().any(|v| v.id == *id))
        {
            return Err(EngineError::InvalidGeometry);
        }
        let eligible = self.eligible(s);
        let mut package_locks = HashMap::new();
        for (&id, &(reference, part)) in &self.locks {
            let c = s
                .schematic
                .components
                .iter_mut()
                .find(|c| c.id == id)
                .ok_or(EngineError::UnknownId)?;
            if !eligible.contains(&c.physical_id())
                || package_locks
                    .insert(c.physical_id(), reference)
                    .is_some_and(|old| old != reference)
            {
                return Err(EngineError::LibraryImport(
                    "Conflicting or excluded lock change".into(),
                ));
            }
            c.part_options.lock_part = part;
        }
        let mut ids = Vec::new();
        for c in &mut s.schematic.components {
            if let Some(&lock) = package_locks.get(&c.physical_id()) {
                c.part_options.lock_designator = lock;
                ids.push(c.id);
            }
        }
        if self.pack {
            let rows = crate::multipart::packing_review(s, self);
            if rows.is_empty() {
                return Err(EngineError::LibraryImport("No safe package completion. Check excluded siblings, locks, supply pins, PartId and available units.".into()));
            }
            ids.extend(crate::multipart::apply_packing(s, rows)?);
        } else {
            let names: HashMap<_, _> = plan_review(s, self)
                .into_iter()
                .map(|r| {
                    (
                        s.schematic
                            .components
                            .iter()
                            .find(|c| c.id == r.component_id)
                            .unwrap()
                            .physical_id(),
                        r.proposed,
                    )
                })
                .collect();
            for c in &mut s.schematic.components {
                if let Some(name) = names.get(&c.physical_id()) {
                    c.designator.clone_from(name);
                    ids.push(c.id);
                }
            }
        }
        ids.sort_unstable();
        ids.dedup();
        Ok(ids)
    }
    pub fn validate(&self, s: &ProjectState) -> Result<(), crate::EngineError> {
        let next = self.preview(s)?;
        eda_format::project_io::validate_project(&next)
            .map_err(|e| crate::EngineError::LibraryImport(e.to_string()))?;
        if !self.pack {
            let mut names = HashMap::new();
            for c in &next.schematic.components {
                let name = c.designator.trim().to_lowercase();
                if !name.is_empty()
                    && !name.ends_with('?')
                    && names
                        .insert(name, c.physical_id())
                        .is_some_and(|old| old != c.physical_id())
                {
                    return Err(crate::EngineError::LibraryImport(format!(
                        "Duplicate {} · reset duplicates or revise scope and locks",
                        c.designator
                    )));
                }
            }
        }
        Ok(())
    }
}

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
    let review = Review {
        numbering: options,
        duplicates: reset_duplicates,
        starts: state
            .schematic
            .sheets
            .iter()
            .filter(|s| sheet.is_none_or(|id| id == s.id))
            .map(|s| (s.id, options.start))
            .collect(),
        ..Default::default()
    };
    plan_review(state, &review)
}
fn plan_review<'a>(state: &'a ProjectState, review: &Review) -> Vec<Annotation<'a>> {
    let options = review.numbering;
    let reset_duplicates = review.duplicates;
    let mut eligible = review.eligible(state);
    for c in &state.schematic.components {
        if c.part_options.lock_designator {
            eligible.remove(&c.physical_id());
        }
    }
    let mut components: Vec<_> = state.schematic.components.iter().collect();
    let pages: HashMap<_, _> = state
        .schematic
        .sheets
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id, i))
        .collect();
    components.sort_by_key(|c| {
        let (x, y) = review.reference(state, c);
        let y = if review.upward { -y } else { y };
        (
            pages.get(&c.sheet_id).copied(),
            if options.columns_first {
                (x, y)
            } else {
                (y, x)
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
            .entry((c.sheet_id, prefix.to_lowercase()))
            .or_insert(u64::from(review.starts[&c.sheet_id].max(1)) - 1);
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
