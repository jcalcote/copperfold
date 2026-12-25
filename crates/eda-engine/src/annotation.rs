use eda_model::{Id, ProjectState};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Review {
    pub reset_only: bool,
    pub order: BTreeMap<Id, u32>,
    pub numeric_suffix: bool,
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
        if self.designator
            && let Some(f) =
                crate::parameters::fields(sym, &c.part_options).find(|f| f.key == "Reference")
        {
            let label = crate::parameters::field_label(
                sym,
                f,
                &c.part_options,
                (c.rotation, c.mirrored),
                &c.designator,
                &c.value,
            );
            return (
                i128::from(c.position.x) + i128::from(label.offset.x),
                i128::from(c.position.y) + i128::from(label.offset.y),
            );
        }
        let corners = crate::alignment::symbol_body_corners(sym).map(pos);
        let xs = corners.map(|p| p.0);
        let ys = corners.map(|p| p.1);
        let left = *xs.iter().min().unwrap();
        let top = *ys.iter().min().unwrap();
        let bottom = *ys.iter().max().unwrap();
        // Sheet units, independent of zoom and font availability. As in draw_symbol_with_leads,
        // automatic text starts 0.5 mm outside the body, manual offsets locate the center.
        // Estimate one em high, 0.55 em per glyph, before screen-space obstacle avoidance.
        let mm = |hundredths: i128| hundredths * 500_000 / 127;
        let gap = mm(50);
        if self.designator {
            return (left, top - gap - mm(225));
        }
        let (mut x0, mut y0, mut x1, mut y1) = (left, top, *xs.iter().max().unwrap(), bottom);
        let o = &c.part_options;
        let reference = sym.shown_designator(&c.designator, self.numeric_suffix);
        let mut below = bottom + gap;
        for (text, height, offset, rotation, above) in [
            (
                (!o.hide_designator).then_some(reference.as_str()),
                mm(225),
                o.designator_offset,
                o.designator_rotation,
                true,
            ),
            (
                (!o.hide_value).then_some(c.value.as_str()),
                mm(200),
                o.value_offset,
                o.value_rotation,
                false,
            ),
            (o.visible_comment(), mm(200), None, None, false),
        ] {
            let Some(text) = text.filter(|t| !t.is_empty()) else {
                continue;
            };
            let width = height * 11 * text.chars().count() as i128 / 20;
            let (x, y) = offset.map(pos).unwrap_or((
                left + width / 2,
                if above {
                    top - gap - height / 2
                } else {
                    below + height / 2
                },
            ));
            let (w, h) = match crate::commands::caption_rotation(rotation, c.rotation, c.mirrored) {
                90 | 270 => (height, width),
                _ => (width, height),
            };
            x0 = x0.min(x - w / 2);
            y0 = y0.min(y - h / 2);
            x1 = x1.max(x + w / 2);
            y1 = y1.max(y + h / 2);
            if !above && offset.is_none() {
                below = y + h / 2 + gap;
            }
        }
        ((x0 + x1).div_euclid(2), (y0 + y1).div_euclid(2))
    }
    pub fn ordered<'a>(&self, state: &'a ProjectState) -> Vec<&'a eda_model::Component> {
        let pages: HashMap<_, _> = state
            .schematic
            .sheets
            .iter()
            .enumerate()
            .map(|(i, p)| {
                (
                    p.id,
                    (self.order.get(&p.id).copied().unwrap_or(i as u32), i),
                )
            })
            .collect();
        let mut rows: Vec<_> = state.schematic.components.iter().collect();
        rows.sort_by_cached_key(|c| {
            let (x, y) = self.reference(state, c);
            let y = if self.upward { -y } else { y };
            (
                pages.get(&c.sheet_id).copied(),
                if self.numbering.columns_first {
                    (x, y)
                } else {
                    (y, x)
                },
                c.id,
            )
        });
        rows
    }
    pub fn preview(&self, s: &ProjectState) -> Result<ProjectState, crate::EngineError> {
        let mut next = s.clone();
        self.stage(&mut next)?;
        Ok(next)
    }
    fn stage(&self, s: &mut ProjectState) -> Result<Vec<Id>, crate::EngineError> {
        use crate::EngineError;
        if self.starts.values().any(|&n| n == 0) {
            return Err(EngineError::InvalidParameters(
                "Start Index must be positive".into(),
            ));
        }
        if self
            .starts
            .keys()
            .any(|id| !s.schematic.sheets.iter().any(|v| v.id == *id))
        {
            return Err(EngineError::UnknownId);
        }
        if !s.schematic.components.iter().any(|c| self.includes(c)) {
            return Err(EngineError::InvalidParameters(
                "Empty scope · include a sheet and check selection".into(),
            ));
        }
        let eligible = self.eligible(s);
        let mut package_locks = HashMap::new();
        let mut changed_locks = HashSet::new();
        let mut mixed = HashSet::new();
        for (&id, &(reference, _)) in &self.locks {
            let c = s
                .schematic
                .components
                .iter()
                .find(|c| c.id == id)
                .ok_or(EngineError::UnknownId)?;
            let package = c.physical_id();
            if package_locks
                .insert(package, reference)
                .is_some_and(|old| old != reference)
            {
                mixed.insert(package);
            }
            if !eligible.contains(&package) {
                return Err(EngineError::InvalidParameters(
                    "Conflicting or excluded lock change".into(),
                ));
            }
            // A tuple carrying only a part edit must not clear another unit's reference lock.
            if reference != c.part_options.lock_designator {
                changed_locks.insert(package);
            }
        }
        if !mixed.is_disjoint(&changed_locks) {
            return Err(EngineError::InvalidParameters(
                "Conflicting package lock changes".into(),
            ));
        }
        let mut ids = Vec::new();
        for c in &mut s.schematic.components {
            let package = c.physical_id();
            let old = (c.part_options.lock_designator, c.part_options.lock_part);
            if changed_locks.contains(&package) {
                c.part_options.lock_designator = package_locks[&package];
            }
            if let Some(&(_, part)) = self.locks.get(&c.id) {
                c.part_options.lock_part = part;
            }
            if old != (c.part_options.lock_designator, c.part_options.lock_part) {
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
        self.checked(s).map(|_| ())
    }
    pub(crate) fn apply(&self, s: &mut ProjectState) -> Result<Vec<Id>, crate::EngineError> {
        let (next, ids) = self.checked(s)?;
        if ids.is_empty() {
            return Err(crate::EngineError::InvalidParameters(
                "No annotation changes".into(),
            ));
        }
        *s = next;
        Ok(ids)
    }
    fn checked(&self, s: &ProjectState) -> Result<(ProjectState, Vec<Id>), crate::EngineError> {
        let mut next = s.clone();
        let ids = self.stage(&mut next)?;
        eda_format::project_io::validate_project(&next)
            .map_err(|e| crate::EngineError::LibraryImport(e.to_string()))?;
        if !self.pack {
            let mut names = HashMap::new();
            let overrides = next
                .schematic
                .sheets
                .iter()
                .flat_map(|s| &s.symbols)
                .flat_map(|v| {
                    v.annotations
                        .iter()
                        .map(|(&id, name)| (crate::channels::scoped(v.id, id), name))
                });
            for (owner, reference) in overrides.chain(
                next.schematic
                    .components
                    .iter()
                    .map(|c| (c.physical_id(), &c.designator)),
            ) {
                let name = reference.trim().to_lowercase();
                if !name.is_empty()
                    && !name.ends_with('?')
                    && names.insert(name, owner).is_some_and(|old| old != owner)
                {
                    return Err(crate::EngineError::InvalidParameters(format!(
                        "Duplicate {} · reset duplicates or revise scope and locks",
                        reference
                    )));
                }
            }
        }
        Ok((next, ids))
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
    plan_review(
        state,
        &numbering_review(state, reset_duplicates, sheet, options),
    )
}
pub(crate) fn numbering_review(
    state: &ProjectState,
    reset_duplicates: bool,
    sheet: Option<Id>,
    options: Numbering,
) -> Review {
    Review {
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
    }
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
    let components = review.ordered(state);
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
            .map(|name| name.trim().to_lowercase()),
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
        if options.renumber
            || (unset && !review.reset_only)
            || !reserved.insert(name.to_lowercase()) && reset_duplicates && !unset
        {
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
        let proposed = if review.reset_only {
            format!("{prefix}?")
        } else {
            loop {
                *number += 1;
                let name = format!("{prefix}{number}");
                if reserved.insert(name.to_lowercase()) {
                    break name;
                }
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

#[cfg(test)]
mod spatial_tests {
    use super::*;
    use crate::{Command, Engine, fixture};
    use eda_model::Point;

    fn grid() -> (ProjectState, Review) {
        let mut s = fixture::power_io();
        let mut c = s.schematic.components[0].clone();
        c.designator = "R?".into();
        c.part_options.value_offset = Some(Point::new(2_000_000, 3_000_000));
        s.schematic.components = [(1, 1), (0, 1), (1, 0), (0, 0)]
            .map(|(x, y)| {
                let mut p = c.clone();
                p.id = Id::new_v4();
                p.position = Point::new(x * 15_000_000, y * 15_000_000);
                p
            })
            .into();
        let r = numbering_review(
            &s,
            false,
            None,
            Numbering {
                renumber: true,
                ..Default::default()
            },
        );
        (s, r)
    }
    #[test]
    fn four_directions_reversed_storage_visible_values_and_ties() {
        let (mut s, mut review) = grid();
        for (columns, up, expected) in [
            (true, false, ["R1", "R3", "R2", "R4"]),
            (true, true, ["R2", "R4", "R1", "R3"]),
            (false, false, ["R1", "R2", "R3", "R4"]),
            (false, true, ["R3", "R4", "R1", "R2"]),
        ] {
            review.numbering.columns_first = columns;
            review.upward = up;
            let next = review.preview(&s).unwrap();
            assert_eq!(
                next.schematic
                    .components
                    .iter()
                    .rev()
                    .map(|c| c.designator.as_str())
                    .collect::<Vec<_>>(),
                expected
            );
            assert_eq!(review.preview(&next).unwrap(), next);
        }
        for c in &mut s.schematic.components {
            c.position = Point::default();
        }
        assert!(review.ordered(&s).windows(2).all(|w| w[0].id < w[1].id));
    }
    #[test]
    fn visible_and_hidden_labels_and_mirrored_anchor() {
        let (s, mut review) = grid();
        let mut a = s.schematic.components[3].clone();
        a.rotation = 90;
        a.mirrored = true;
        let baseline = review.reference(&s, &a);
        a.part_options.value_offset = Some(Point::new(30_000_000, 30_000_000));
        assert_ne!(review.reference(&s, &a), baseline);
        a.part_options.hide_value = true;
        let hidden = review.reference(&s, &a);
        a.part_options.value_offset = None;
        assert_eq!(hidden, review.reference(&s, &a));
        a.part_options.comment = Some("visible parameter stretching far outside the body".into());
        assert_ne!(hidden, review.reference(&s, &a));
        a.part_options.hide_comment = true;
        assert_eq!(hidden, review.reference(&s, &a));
        review.designator = true;
        let anchor = review.reference(&s, &a);
        a.part_options.hide_designator = true;
        assert_eq!(anchor, review.reference(&s, &a));
        a.part_options.designator_offset = Some(Point::new(40_000_000, 30_000_000));
        assert_eq!(review.reference(&s, &a), (-30_000_000, -40_000_000));
        review.designator = false;
        let no_ref = review.reference(&s, &a);
        a.part_options.designator_offset = None;
        assert_eq!(review.reference(&s, &a), no_ref);
    }
    #[test]
    fn direct_and_reviewed_commands_block_unresolved_duplicates_and_noops() {
        let mut s = fixture::power_io();
        let mut r = numbering_review(&s, true, None, Numbering::default());
        let mut e = Engine::new(s.clone());
        let rev = e.revision();
        let first = &s.schematic.components[0];
        r.locks.insert(
            first.id,
            (
                first.part_options.lock_designator,
                first.part_options.lock_part,
            ),
        );
        assert!(
            e.execute(
                rev,
                Command::ReviewAnnotation {
                    review: Box::new(r.clone())
                }
            )
            .is_err()
        );
        assert_eq!(e.revision(), rev);
        r.locks.clear();
        for (c, name) in s
            .schematic
            .components
            .iter_mut()
            .filter(|c| c.designator.starts_with('C'))
            .zip(["C1", "c1", "C?"])
        {
            c.designator = name.into();
            c.part_options.lock_designator = name != "C?";
        }
        let mut e = Engine::new(s.clone());
        let rev = e.revision();
        for cmd in [
            Command::ReviewAnnotation {
                review: Box::new(r),
            },
            Command::AnnotateSchematic {
                numbering: Numbering::default(),
                reset_duplicates: true,
                sheet_id: None,
            },
        ] {
            assert!(
                e.execute(rev, cmd)
                    .unwrap_err()
                    .to_string()
                    .contains("Duplicate")
            );
            assert_eq!(e.snapshot(), &s);
            assert_eq!(e.revision(), rev);
        }
    }
    #[test]
    fn maximum_start_sheet_order_prefixes_and_reset_stage() {
        let (mut s, mut r) = grid();
        let mut other = s.schematic.sheets[0].clone();
        other.id = Id::new_v4();
        let id = other.id;
        s.schematic.sheets.push(other);
        r.starts.values_mut().for_each(|v| *v = u32::MAX);
        r.starts.insert(id, u32::MAX);
        r.order.insert(id, 0);
        r.order.insert(s.schematic.sheets[0].id, 1);
        let rows = &mut s.schematic.components;
        rows[0].sheet_id = id;
        rows[1].designator = "r4294967295".into();
        rows[1].part_options.lock_designator = true;
        rows[2].designator = "C8".into();
        r.reset_only = true;
        let stage = r.preview(&s).unwrap();
        assert_eq!(stage.schematic.components[2].designator, "C?");
        r.reset_only = false;
        let next = r.preview(&s).unwrap();
        let rows = &next.schematic.components;
        assert_eq!(rows[0].designator, "R4294967296");
        assert_eq!(rows[1].designator, "r4294967295");
        assert_eq!(rows[2].designator, "C4294967295");
        assert_eq!(rows[3].designator, "R4294967297");
        r.starts.insert(id, 0);
        assert!(r.preview(&s).unwrap_err().to_string().contains("positive"));
        r.starts.clear();
        assert!(
            r.preview(&s)
                .unwrap_err()
                .to_string()
                .contains("Empty scope")
        );
    }
}
