//! Immutable, portable revisions of generic designs. Projects retain local copies.
pub mod batch;
pub mod updates;
use crate::{
    active_bom as bom,
    commands::ApplyEffects,
    generic::{self, Spec, Target},
};
use anyhow::{Context, Result, ensure};
use eda_model::{
    Id, ProjectState,
    sourcing::{Choice, ManufacturerPart, RevisionRef, Solutions},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub identity: RevisionRef,
    pub parent: Option<String>,
    pub spec: Spec,
    pub models: String,
    pub candidates: Vec<ManufacturerPart>,
}
fn hash(value: impl Serialize) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(&value)?)))
}
fn local(s: &ProjectState, id: Id) -> Result<&eda_model::Component> {
    s.schematic
        .components
        .iter()
        .find(|c| c.id == id)
        .context("Component missing")
}
fn design(spec: &Spec) -> Result<Id> {
    let mut r = spec.ratings.clone();
    r.invalidate();
    Ok(bom::key(
        spec.part()?.symbol.id,
        Some(spec.footprint()?.id),
        &spec.value,
        r,
    ))
}
fn models(spec: &Spec) -> Result<String> {
    let part = spec.part()?;
    hash((
        &part.symbol.pins,
        &part.symbol.artwork,
        &part.symbol.annotations,
        part.simulation_models(),
        spec.footprint()?,
    ))
}
// Both sides must be reproducible. In particular, comparing against only the
// proposed footprint would silently discard a STEP attachment on the old one.
fn portable(s: &ProjectState, spec: &Spec, id: Option<Id>) -> Result<()> {
    spec.check_geometry_for(s, id)?;
    let fp = spec.footprint()?;
    ensure!(
        crate::mechanical::linked(s, fp.id).is_none(),
        "Linked STEP differs. Use a custom part copy."
    );
    let generated = spec.part()?;
    let actual = spec.project_part_for(s, id)?;
    ensure!(
        updates::same_symbol(&actual.symbol, &generated.symbol),
        "Project symbol or model differs. Use a custom part copy."
    );
    Ok(())
}

fn current(s: &ProjectState, id: Id, spec: &Spec) -> Result<Spec> {
    let c = local(s, id)?;
    ensure!(
        c.symbol_id == spec.part()?.symbol.id && c.part_options.generic.is_some(),
        "Different family or pin topology. Place separately."
    );
    let old = Spec::from_component(s, c)
        .context("Cannot reproduce the local generic. Use a custom part copy.")?;
    ensure!(
        Some(old.footprint()?.id) == c.footprint_id,
        "Local footprint differs. Use a custom part copy."
    );
    portable(s, &old, Some(id))?;
    Ok(old)
}

pub fn capture(
    s: &ProjectState,
    mut spec: Spec,
    id: Option<Id>,
    parent: Option<&Entry>,
) -> Result<Entry> {
    spec.validate()?;
    if let Some(id) = id {
        current(s, id, &spec)?;
    }
    portable(s, &spec, id)?;
    let previous = id
        .map(|id| local(s, id))
        .transpose()?
        .and_then(|c| c.part_options.library_revision.as_deref());
    if let Some(entry) = parent {
        entry.compare(s, id)?;
        ensure!(
            entry.spec.part()?.symbol.id == spec.part()?.symbol.id,
            "Changing pin topology requires a new family"
        );
    }
    let base = parent.map(|entry| &entry.identity).or(previous);
    spec.ratings.invalidate();
    let key = design(&spec)?;
    // A file opened for editing may never have been placed in this project.
    // An explicit local group (even empty) takes precedence over the file.
    let mut candidates: Vec<_> = if let Some(group) = bom::group(s, key) {
        group
            .choices
            .iter()
            .filter(|c| !c.project_only)
            .map(|c| c.part.clone())
            .collect()
    } else if let Some(entry) = parent
        && design(&entry.spec)? == key
    {
        entry.candidates.clone()
    } else {
        Vec::new()
    };
    for part in &mut candidates {
        part.fit_checked = false;
        part.pin_map_checked = false;
    }
    let mut entry = Entry {
        identity: RevisionRef {
            family_id: base.map_or_else(Id::new_v4, |p| p.family_id),
            number: base
                .map_or(Some(1), |p| p.number.checked_add(1))
                .context("Revision limit")?,
            digest: String::new(),
        },
        parent: base.map(|r| r.digest.clone()),
        models: models(&spec)?,
        spec,
        candidates,
    };
    entry.identity.digest = entry.digest()?;
    entry.validate()?;
    Ok(entry)
}
impl Entry {
    fn digest(&self) -> Result<String> {
        hash((
            "component/v1",
            self.identity.family_id,
            self.identity.number,
            &self.parent,
            &self.spec,
            &self.models,
            &self.candidates,
        ))
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.identity.family_id.is_nil()
                && self.identity.number > 0
                && self
                    .parent
                    .as_ref()
                    .is_none_or(|d| d.len() == 64 && d.bytes().all(|c| c.is_ascii_hexdigit()))
                && (self.identity.number == 1) == self.parent.is_none()
                && self.identity.digest == self.digest()?,
            "Invalid revision or modified content"
        );
        self.spec.validate()?;
        let mut clean = self.spec.ratings.clone();
        clean.invalidate();
        ensure!(
            clean == self.spec.ratings,
            "Review and supplier assignments are local"
        );
        ensure!(
            models(&self.spec)? == self.models,
            "Generator differs from the library revision"
        );
        ensure!(self.candidates.len() <= 128, "Too many Part Choices");
        let mut seen = std::collections::HashSet::new();
        for p in &self.candidates {
            ensure!(
                !p.pin_map_checked && !p.fit_checked,
                "Pin and fit checks are local"
            );
            ensure!(
                seen.insert((p.manufacturer.to_ascii_lowercase(), &p.mpn)),
                "Duplicate manufacturer part"
            );
            bom::valid(&Choice {
                part: p.clone(),
                ..Default::default()
            })?;
        }
        Ok(())
    }
    pub fn compare(&self, s: &ProjectState, id: Option<Id>) -> Result<Vec<String>> {
        self.compare_source(s, id, false)
    }
    fn compare_source(
        &self,
        s: &ProjectState,
        id: Option<Id>,
        restore: bool,
    ) -> Result<Vec<String>> {
        self.validate()?;
        portable(s, &self.spec, id)?;
        let fp = self.spec.footprint()?;
        let mut changes = vec![
            format!(
                "Proposed · {} · revision {} · {} · {}",
                self.spec.family, self.identity.number, self.spec.value, fp.name
            ),
            format!("{} · {}", self.identity.family_id, self.identity.digest),
        ];
        let key = design(&self.spec)?;
        if let Some(id) = id {
            let c = local(s, id)?;
            ensure!(
                !c.part_options.locked && !c.part_options.lock_part && c.package_id.is_none(),
                "Unlock the single-part component before changing its revision"
            );
            let mut local_spec = current(s, id, &self.spec)?;
            if restore {
                ensure!(
                    c.part_options.library_revision.as_deref() == Some(&self.identity),
                    "Restore requires the exact linked revision"
                );
            } else if let Some(old) = &c.part_options.library_revision {
                ensure!(
                    self.identity.family_id == old.family_id
                        && Some(&old.digest) == self.parent.as_ref()
                        && old.number.checked_add(1) == Some(self.identity.number),
                    "Choose the direct successor of this revision"
                );
            }
            let old_fp = local_spec.footprint()?;
            changes.push(format!(
                "Current · {} · {} · {}",
                c.designator, c.value, old_fp.name
            ));
            if let Some(link) = &c.part_options.library_revision {
                changes.push(format!(
                    "Basis · {} · revision {} · {}",
                    link.family_id, link.number, link.digest
                ));
            } else {
                changes.push("Unlinked · first adoption".into());
            }
            local_spec.ratings.invalidate();
            differences(
                &mut changes,
                "",
                &serde_json::to_value(&local_spec)?,
                &serde_json::to_value(&self.spec)?,
            );
            if old_fp != fp {
                changes.push(format!(
                    "Footprint · {} -> {} · review routing and clearances in PCB ECO",
                    old_fp.name, fp.name
                ));
                let pads = |f: &eda_model::Footprint| {
                    let mm = crate::library::authoring::length;
                    f.pads
                        .iter()
                        .map(|p| {
                            format!(
                                "{:.4} × {:.4} · drill {:.4} · at {:.4}, {:.4} mm",
                                mm(p.width),
                                mm(p.height),
                                mm(p.drill),
                                mm(p.position.x),
                                mm(p.position.y)
                            )
                        })
                        .collect::<Vec<_>>()
                };
                for (i, (a, b)) in pads(&old_fp).iter().zip(pads(&fp)).enumerate() {
                    if *a != b {
                        changes.push(format!("Pad {} · {a} -> {b}", fp.pads[i].number));
                    }
                }
            } else {
                changes.push("Footprint identical".into());
            }
            changes.push("Symbol pins and geometry identical".into());
            let old_key = design(&local_spec)?;
            if key != old_key {
                changes.push("Design changed -> review, order and approval do not transfer. Check ActiveBOM and PCB ECO.".into());
                if let Some(g) = bom::group(s, old_key) {
                    for choice in &g.choices {
                        changes.push(format!(
                            "Previous design only · {} {}",
                            choice.part.manufacturer, choice.part.mpn
                        ));
                    }
                }
            } else {
                changes.push("Identical requirements · retain local review and ordering".into());
            }
        } else {
            changes.push("New placement · check ActiveBOM and PCB ECO".into());
        }
        let group = bom::group(s, key);
        let mut count = group.map_or(0, |g| g.choices.len());
        if let Some(g) = group {
            for choice in &g.choices {
                let p = &choice.part;
                if let Some(incoming) = self.candidates.iter().find(|q| same_part(p, q)) {
                    changes.push(format!(
                        "Local wins · {} {} · {} · local -> incoming (ignored)",
                        p.manufacturer, p.mpn, p.document
                    ));
                    let status = |checked| if checked { "checked" } else { "unchecked" };
                    changes.push(format!(
                        "Retain local pin map ({}) and fit ({}), {} and supplier offers",
                        status(p.pin_map_checked),
                        status(p.fit_checked),
                        if choice.approval.is_some() {
                            "existing approval record"
                        } else {
                            "no approval"
                        }
                    ));
                    let mut local = p.clone();
                    local.pin_map_checked = false;
                    local.fit_checked = false;
                    differences(
                        &mut changes,
                        "Candidate",
                        &serde_json::to_value(local)?,
                        &serde_json::to_value(incoming)?,
                    );
                } else {
                    changes.push(format!(
                        "Keep local · {} {} · {}",
                        p.manufacturer, p.mpn, p.document
                    ));
                }
            }
        }
        for p in &self.candidates {
            if group.is_some_and(|g| g.choices.iter().any(|c| same_part(&c.part, p))) {
                continue;
            }
            count += 1;
            changes.push(format!(
                "Add unreviewed -> {} {} · {} · {} · {}",
                p.manufacturer, p.mpn, p.document, p.value, p.package
            ));
        }
        ensure!(
            count <= 128,
            "Too many merged choices. Reduce local Part Choices before import."
        );
        changes.push("Imported candidates need local pin, fit and approval checks.".into());
        Ok(changes)
    }
}
fn same_part(a: &ManufacturerPart, b: &ManufacturerPart) -> bool {
    a.manufacturer.eq_ignore_ascii_case(&b.manufacturer) && a.mpn == b.mpn
}

// Recurse over the recipe so changes to individual dimensions, tolerances,
// sources and array parameters remain visible even for same-name packages.
fn differences(out: &mut Vec<String>, path: &str, a: &serde_json::Value, b: &serde_json::Value) {
    use serde_json::Value;
    if a == b {
        return;
    }
    if a.is_object() || b.is_object() {
        let keys = [a, b]
            .into_iter()
            .filter_map(Value::as_object)
            .flat_map(|o| o.keys())
            .collect::<std::collections::BTreeSet<_>>();
        for key in keys {
            let name = key.replace('_', " ");
            let label = if path.is_empty() {
                name
            } else {
                format!("{path} · {name}")
            };
            differences(out, &label, &a[key], &b[key]);
        }
    } else if a.is_array() || b.is_array() {
        for i in 0..a
            .as_array()
            .map_or(0, Vec::len)
            .max(b.as_array().map_or(0, Vec::len))
        {
            differences(out, &format!("{path} {}", i + 1), &a[i], &b[i]);
        }
    } else {
        let label = path
            .replace("voltage mv", "Voltage mV")
            .replace(" um", " µm");
        out.push(format!("{label} · {a} -> {b}"));
    }
}

pub(crate) fn apply(s: &mut ProjectState, entry: Entry, target: Target) -> Result<ApplyEffects> {
    let id = match target {
        Target::Edit { component_id, .. } => Some(component_id),
        _ => None,
    };
    entry.compare(s, id)?;
    let key = design(&entry.spec)?;
    let mut spec = entry.spec;
    if let Some(id) = id {
        let c = local(s, id)?;
        if !spec.requirements_changed(c, spec.footprint()?.id) {
            spec.ratings = c
                .part_options
                .generic
                .clone()
                .context("Missing requirements")?;
        }
    }
    let mut effects = generic::put(s, spec, target)?;
    let cid = id.unwrap_or_else(|| effects.0[0]);
    s.schematic
        .components
        .iter_mut()
        .find(|c| c.id == cid)
        .context("Component missing")?
        .part_options
        .library_revision = Some(Box::new(entry.identity));
    merge_candidates(s, key, entry.candidates, &mut effects)?;
    Ok(effects)
}
fn merge_candidates(
    s: &mut ProjectState,
    key: Id,
    candidates: Vec<ManufacturerPart>,
    effects: &mut ApplyEffects,
) -> Result<()> {
    let mut g = bom::group(s, key).cloned().unwrap_or(Solutions {
        id: key,
        revision: 0,
        choices: vec![],
    });
    let before = g.choices.len();
    for mut p in candidates {
        if !g.choices.iter().any(|c| same_part(&c.part, &p)) {
            p.pin_map_checked = false;
            p.fit_checked = false;
            g.choices.push(Choice {
                part: p,
                ..Default::default()
            });
        }
    }
    if before != g.choices.len() {
        ensure!(g.choices.len() <= 128, "Too many merged choices");
        g.revision = g.revision.checked_add(1).context("Revision overflow")?;
        if let Some(old) = s.symbols.solutions.iter_mut().find(|x| x.id == key) {
            *old = g;
        } else {
            s.symbols.solutions.push(g);
        }
        effects.0.push(key);
        if !effects.1.contains(&s.symbols.id) {
            effects.1.push(s.symbols.id);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revision_model_drift_and_combined_candidate_limit() -> Result<()> {
        let mut state = crate::fixture::empty_project("limit");
        let spec = generic::family("r").unwrap().draft();
        let mut entry = capture(&state, spec.clone(), None, None)?;
        let mut changed = entry.clone();
        changed.models = "retired generator".into();
        changed.identity.digest = changed.digest()?;
        assert!(
            changed
                .validate()
                .unwrap_err()
                .to_string()
                .contains("Generator")
        );
        let part = |mpn: String| ManufacturerPart {
            manufacturer: "Example".into(),
            mpn,
            ..Default::default()
        };
        entry.candidates.push(part("new".into()));
        entry.identity.digest = entry.digest()?;
        entry.validate()?;
        state.symbols.solutions.push(Solutions {
            id: design(&spec)?,
            revision: 1,
            choices: (0..128)
                .map(|i| Choice {
                    part: part(i.to_string()),
                    ..Default::default()
                })
                .collect(),
        });
        let target = Target::Place {
            sheet_id: state.schematic.sheets[0].id,
            designator: "R1".into(),
            position: crate::Coordinate {
                x: "30".into(),
                y: "30".into(),
                unit: eda_model::Unit::Millimeter,
            },
            rotation: 0,
            mirrored: false,
            cut_wire: None,
        };
        let before = serde_json::to_value(&state)?;
        let error = apply(&mut state, entry.clone(), target).unwrap_err();
        assert!(error.to_string().contains("merged choices"));
        assert_eq!(before, serde_json::to_value(&state)?);
        entry.candidates[0].mpn = "0".into();
        entry.candidates[0].ratings.voltage_mv = 35000;
        entry.candidates[0].document = "Doc".into();
        entry.identity.digest = entry.digest()?;
        let local = &mut state.symbols.solutions[0].choices[0];
        local.part.ratings.voltage_mv = 99000;
        local.part.document = "New".into();
        local.part.pin_map_checked = true;
        local.part.fit_checked = true;
        local.approval = Some("record".into());
        let comparison = entry.compare(&state, None)?.join("\n");
        for expected in [
            "Local wins",
            "pin map (checked)",
            "fit (checked)",
            "existing approval record",
            "99000 -> 35000",
            r#""New" -> "Doc""#,
        ] {
            assert!(comparison.contains(expected), "{comparison}");
        }
        Ok(())
    }
}
