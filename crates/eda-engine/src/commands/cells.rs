//! A List or Properties transaction. The session has already checked the
//! owner and revision and supplied a private working copy of the project.
use super::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Value,
    Designator,
    Name,
    Width,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub id: Id,
    pub field: Field,
    /// Resolved literal, in millimetres for a track width.
    pub value: String,
}

pub(super) fn apply(
    s: &mut ProjectState,
    document: Id,
    edits: Vec<Edit>,
) -> Result<ApplyEffects, EngineError> {
    use Field::*;
    let error = |message: &str| EngineError::InvalidParameters(message.into());
    let mut pending = HashMap::new();
    let mut changed = HashSet::new();
    if edits.is_empty() || document.is_nil() {
        return Err(EngineError::UnknownId);
    }
    for e in edits {
        if e.value.len() > 16384 || e.value.contains(['\r', '\n', '\t', '\0']) {
            return Err(error("Use single-line values up to 16 KiB"));
        }
        if pending.insert((e.id, e.field), e.value).is_some() {
            return Err(error("Duplicate destination cell"));
        }
    }
    let root = if document == s.pcb.id {
        use eda_model::dimension::{Microns, scalar};
        for track in &mut s.pcb.tracks {
            let Some(value) = pending.remove(&(track.id, Width)) else {
                continue;
            };
            if track.locked {
                return Err(error("Unlock the track first"));
            }
            let width = Microns::parse(&value, "mm")
                .filter(|w| w.valid() && w.native() > 0)
                .ok_or_else(|| error("Invalid track width"))?;
            if scalar(track.width, track.width_nm) != width {
                track.width = width.native();
                track.width_nm = Some(width.nm() as i64);
                changed.insert(track.id);
            }
        }
        s.pcb.id
    } else {
        let sheets: HashSet<_> = s
            .schematic
            .sheets
            .iter()
            .filter(|p| s.schematic.file_id(p) == document)
            .map(|p| p.id)
            .collect();
        let mut packages = HashMap::new();
        let mut renamed = false;
        let mut touched = HashSet::new();
        for c in &mut s.schematic.components {
            if !sheets.contains(&c.sheet_id) {
                continue;
            }
            for field in [Value, Designator] {
                let Some(value) = pending.remove(&(c.id, field)) else {
                    continue;
                };
                let o = &c.part_options;
                if o.locked
                    || (field == Value && o.lock_value)
                    || (field == Designator && o.lock_designator)
                {
                    return Err(error("Unlock the component and its field first"));
                }
                touched.insert((c.id, field));
                if let Some(old) = packages.insert((c.physical_id(), field), value.clone())
                    && old != value
                {
                    return Err(error("Use the same value on every part of a package"));
                }
                if field == Designator {
                    if value.trim().is_empty() || value.trim() != value || value.ends_with('?') {
                        return Err(error(
                            "Enter a complete designator without surrounding spaces",
                        ));
                    }
                    if c.designator != value {
                        c.designator = value;
                        renamed = true;
                        changed.insert(c.id);
                    }
                } else if c.value != value {
                    let symbol = s
                        .symbols
                        .symbols
                        .iter()
                        .find(|sym| sym.id == c.symbol_id)
                        .ok_or(EngineError::MissingLibraryObject)?;
                    crate::generic::validate_value(symbol, &value)?;
                    invalidate_order(c, crate::generic::family_of(symbol).is_some());
                    c.value = value;
                    changed.insert(c.id);
                }
            }
        }
        for c in &s.schematic.components {
            for field in [Value, Designator] {
                if packages.contains_key(&(c.physical_id(), field))
                    && !touched.contains(&(c.id, field))
                {
                    return Err(error("Select every part of a package in one document"));
                }
            }
        }
        if renamed {
            let mut names = HashMap::new();
            for (_, package, _, name) in crate::channels::physical_occurrences(&s.schematic) {
                let key = name.trim().to_lowercase();
                if !key.is_empty()
                    && !key.ends_with('?')
                    && names.insert(key, package).is_some_and(|old| old != package)
                {
                    return Err(error(&format!("Duplicate designator {name}")));
                }
            }
        }
        for label in &mut s.schematic.labels {
            if !sheets.contains(&label.sheet_id) || label.power.is_some() {
                continue;
            }
            if let Some(value) = pending.remove(&(label.id, Name)) {
                if !eda_model::schematic::valid_signal(&value, s.manifest.exact_names()) {
                    return Err(error("Invalid net label"));
                }
                if label.name != value {
                    crate::bus::check_declaration(&value, s.manifest.exact_names())?;
                    label.name = value;
                    changed.insert(label.id);
                }
            }
        }
        s.schematic.id
    };
    if !pending.is_empty() {
        return Err(error(
            "Missing object, wrong document or incompatible field",
        ));
    }
    let mut ids: Vec<_> = changed.into_iter().collect();
    ids.sort_unstable();
    Ok((ids, vec![root], vec![]))
}
