//! Immutable, portable revisions of generic designs. Projects retain local copies.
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
pub fn capture(
    s: &ProjectState,
    mut spec: Spec,
    id: Option<Id>,
    parent: Option<&Entry>,
) -> Result<Entry> {
    spec.validate()?;
    let previous = id
        .map(|id| local(s, id))
        .transpose()?
        .and_then(|c| c.part_options.library_revision.as_deref());
    if let Some(entry) = parent {
        entry.validate()?;
    }
    let base = parent.map(|entry| &entry.identity).or(previous);
    let fp = spec.footprint()?;
    if let Some(old) = s.footprints.footprints.iter().find(|p| p.id == fp.id) {
        ensure!(
            old == &fp,
            "Local footprint or linked STEP differs. Use a custom part copy."
        );
    }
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
            self.identity.number > 0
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
        for p in &self.candidates {
            bom::valid(&Choice {
                part: p.clone(),
                ..Default::default()
            })?;
        }
        Ok(())
    }
    pub fn compare(&self, s: &ProjectState, id: Option<Id>) -> Result<Vec<String>> {
        self.validate()?;
        let mut changes = vec![format!(
            "{} · revision {} · {} · {} · {} candidates",
            self.spec.family,
            self.identity.number,
            self.spec.value,
            self.spec.footprint()?.name,
            self.candidates.len()
        )];
        if let Some(id) = id {
            let c = local(s, id)?;
            ensure!(
                c.symbol_id == self.spec.part()?.symbol.id && c.part_options.generic.is_some(),
                "Different family or pin topology. Place separately."
            );
            if let Some(old) = &c.part_options.library_revision {
                ensure!(
                    self.identity.family_id == old.family_id
                        && Some(&old.digest) == self.parent.as_ref()
                        && old.number.checked_add(1) == Some(self.identity.number),
                    "Choose the direct successor of this revision"
                );
            }
            if c.value != self.spec.value {
                changes.push(format!("Value {} → {}", c.value, self.spec.value));
            }
            if c.footprint_id != Some(self.spec.footprint()?.id) {
                changes.push("Footprint changes. Review PCB ECO.".into());
            }
            let mut r = c.part_options.generic.clone().unwrap();
            r.invalidate();
            if r != self.spec.ratings {
                changes.push("Electrical requirements change".into());
            }
        }
        for p in &self.candidates {
            changes.push(format!("{} {} · {}", p.manufacturer, p.mpn, p.document));
        }
        changes.push("Review again after import. Existing local choices win for the same manufacturer and MPN.".into());
        Ok(changes)
    }
}
pub(crate) fn apply(s: &mut ProjectState, entry: Entry, target: Target) -> Result<ApplyEffects> {
    let id = match target {
        Target::Edit { component_id, .. } => Some(component_id),
        _ => None,
    };
    entry.compare(s, id)?;
    let key = design(&entry.spec)?;
    let mut effects = generic::put(s, entry.spec, target)?;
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
        if !g.choices.iter().any(|c| {
            c.part.manufacturer.eq_ignore_ascii_case(&p.manufacturer) && c.part.mpn == p.mpn
        }) {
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
