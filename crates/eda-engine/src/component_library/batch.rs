//! Flat-folder publication is external to the project session. Inputs are
//! portable snapshots only. In particular, never look up project BOM groups.
use super::*;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub fn read(path: &Path) -> Result<Entry> {
    Ok(snapshot(path)?.0)
}
fn snapshot(path: &Path) -> Result<(Entry, String)> {
    ensure!(
        path.extension()
            .is_some_and(|ext| eda_format::native::REVISION.matches(ext)),
        "Choose a .cfrev file"
    );
    ensure!(path.is_file(), "Choose a regular .cfrev file");
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(4_000_001)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 4_000_000, "Revision exceeds 4 MB");
    let entry: Entry = serde_json::from_slice(&bytes)?;
    entry.validate()?;
    Ok((entry, format!("{:x}", Sha256::digest(bytes))))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub origin: usize,
    pub family_id: Id,
    pub spec: Spec,
}
impl Draft {
    pub fn duplicate(&self) -> Self {
        Self {
            family_id: Id::new_v4(),
            ..self.clone()
        }
    }
    pub fn assign(&mut self, donor: &Entry) -> Result<()> {
        let mut spec = self.spec.clone();
        compatible(&self.spec, &donor.spec)?;
        spec.package.clone_from(&donor.spec.package);
        spec.physical.clone_from(&donor.spec.physical);
        spec.arrays.clone_from(&donor.spec.arrays);
        ensure!(models(&spec)? == donor.models, "Model digest mismatch");
        self.spec = spec;
        Ok(())
    }
}

fn compatible(old: &Spec, new: &Spec) -> Result<()> {
    ensure!(
        old.family == new.family
            && old.part()?.symbol.pins == new.part()?.symbol.pins
            && old.part()?.symbol.id == new.part()?.symbol.id,
        "Incompatible family or terminal layout ({} -> {})",
        old.family,
        new.family
    );
    Ok(())
}

pub struct Library {
    directory: PathBuf,
    sources: Vec<(PathBuf, Entry)>,
    pinned: BTreeMap<PathBuf, String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub path: PathBuf,
    pub entry: Entry,
    pub origin: usize,
    pub changes: Vec<String>,
}
struct Publication<'a> {
    library: &'a Library,
    outputs: Vec<Output>,
}

impl Library {
    pub fn sources(&self) -> &[(PathBuf, Entry)] {
        &self.sources
    }
    pub fn open(mut sources: Vec<(PathBuf, Entry)>) -> Result<Self> {
        let directory = sources
            .first()
            .context("Select at least one revision")?
            .0
            .parent()
            .context("Missing folder")?
            .canonicalize()?;
        let mut ids = HashSet::new();
        for (path, e) in &mut sources {
            ensure!(
                path.parent().context("Missing folder")?.canonicalize()? == directory,
                "Select one library folder"
            );
            *path = directory.join(path.file_name().context("Missing file name")?);
            ensure!(
                ids.insert(e.identity.family_id),
                "Select only the latest revision once per family"
            );
        }
        let mut lib = Self {
            directory,
            sources,
            pinned: Default::default(),
        };
        lib.pinned = lib.inspect(&[], &[])?;
        Ok(lib)
    }
    fn inspect(&self, outputs: &[Output], written: &[Output]) -> Result<BTreeMap<PathBuf, String>> {
        let mut seen = BTreeMap::new();
        let mut families = BTreeMap::<Id, BTreeMap<u32, Entry>>::new();
        for item in fs::read_dir(&self.directory)? {
            let item = item?;
            let path = item.path();
            if !path
                .extension()
                .is_some_and(|ext| eda_format::native::REVISION.matches(ext))
            {
                continue;
            }
            ensure!(
                item.file_type()?.is_file(),
                "Expected regular file · {}",
                path.display()
            );
            let (entry, digest) = snapshot(&path).with_context(|| path.display().to_string())?;
            if let Some(out) = written.iter().find(|o| o.path == path) {
                ensure!(out.entry == entry, "Concurrent change · {}", path.display());
                continue;
            }
            let id = entry.identity.family_id;
            if !self.sources.iter().any(|(_, e)| e.identity.family_id == id)
                && !outputs.iter().any(|o| o.entry.identity.family_id == id)
            {
                continue;
            }
            seen.insert(path.clone(), digest);
            let number = entry.identity.number;
            ensure!(
                families
                    .entry(id)
                    .or_default()
                    .insert(number, entry)
                    .is_none(),
                "Duplicate or forked revision {id} r{number} · {}",
                path.display()
            );
        }
        for (path, entry) in &self.sources {
            let id = entry.identity.family_id;
            ensure!(
                seen.contains_key(path),
                "Missing source · {}",
                path.display()
            );
            let family = families
                .get(&id)
                .with_context(|| format!("Stale source · family changed · {}", path.display()))?;
            ensure!(
                family.last_key_value().map(|(_, e)| e) == Some(entry) && read(path)? == *entry,
                "Stale source · refresh and select the latest revision · {}",
                path.display()
            );
            let mut previous: Option<&Entry> = None;
            for e in family.values() {
                if let Some(prev) = previous {
                    ensure!(
                        e.identity.number == prev.identity.number + 1
                            && e.parent.as_ref() == Some(&prev.identity.digest),
                        "Broken parent link · {id} r{}",
                        e.identity.number
                    );
                    compatible(&prev.spec, &e.spec)?;
                }
                previous = Some(e);
            }
        }
        for o in outputs {
            if o.entry.parent.is_none() {
                ensure!(
                    !families.contains_key(&o.entry.identity.family_id),
                    "Copy identity already exists"
                );
            }
        }
        Ok(seen)
    }
    pub fn drafts(&self) -> Vec<Draft> {
        self.sources
            .iter()
            .enumerate()
            .map(|(origin, (_, e))| Draft {
                origin,
                family_id: e.identity.family_id,
                spec: e.spec.clone(),
            })
            .collect()
    }
    pub fn revise(&self, d: &Draft) -> Result<Option<Output>> {
        let (_, parent) = self.sources.get(d.origin).context("Unknown source")?;
        let copy = d.family_id != parent.identity.family_id;
        let spec = d.spec.clone();
        if !copy && spec == parent.spec {
            return Ok(None);
        }
        spec.validate()?;
        compatible(&parent.spec, &spec)?;
        ensure!(spec.mode == parent.spec.mode, "Symbol mode is fixed");
        let number = if copy {
            1
        } else {
            parent
                .identity
                .number
                .checked_add(1)
                .context("Revision limit")?
        };
        let mut entry = Entry {
            identity: RevisionRef {
                family_id: d.family_id,
                number,
                digest: String::new(),
            },
            candidates: if !copy && design(&parent.spec)? == design(&spec)? {
                parent.candidates.clone()
            } else {
                vec![]
            },
            parent: (!copy).then(|| parent.identity.digest.clone()),
            models: models(&spec)?,
            spec,
        };
        entry.identity.digest = entry.digest()?;
        entry.validate()?;
        let mut changes = vec![];
        differences(
            &mut changes,
            "",
            &serde_json::to_value(&parent.spec)?,
            &serde_json::to_value(&entry.spec)?,
        );
        if entry.models != parent.models {
            changes.push(format!("Model · {} -> {}", parent.models, entry.models));
        }
        changes.push(format!(
            "Reusable candidates · {} -> {}",
            parent.candidates.len(),
            entry.candidates.len()
        ));
        let path = self
            .directory
            .join(format!("{}-r{number}.cfrev", d.family_id));
        Ok(Some(Output {
            path,
            entry,
            origin: d.origin,
            changes,
        }))
    }
    pub fn review(&self, rows: &[Draft]) -> Result<Vec<Output>> {
        let mut ids = HashSet::new();
        let mut outputs = vec![];
        for row in rows {
            ensure!(ids.insert(row.family_id), "Duplicate family");
            if let Some(out) = self.revise(row)? {
                outputs.push(out);
            }
        }
        self.recheck(&outputs, &[])?;
        Ok(outputs)
    }
    fn recheck(&self, outputs: &[Output], written: &[Output]) -> Result<()> {
        for out in &outputs[written.len()..] {
            ensure!(
                !out.path.try_exists()?,
                "Destination exists · {}",
                out.path.display()
            );
        }
        ensure!(
            self.inspect(outputs, written)? == self.pinned,
            "Library changed · refresh sources before editing"
        );
        Ok(())
    }
    pub fn publish(&self, rows: &[Draft], approved: &[Output]) -> Result<()> {
        let outputs = self.review(rows)?;
        ensure!(approved == outputs, "Batch changed · review again");
        Publication {
            library: self,
            outputs,
        }
        .commit(|_| Ok(()))
    }
}
impl Publication<'_> {
    fn commit(self, mut before_link: impl FnMut(usize) -> Result<()>) -> Result<()> {
        // Keep a second link to each staged file until the entire set has
        // passed its final check. Roll back only paths still pointing to ours.
        let mut staged = vec![];
        for out in &self.outputs {
            let mut file = tempfile::NamedTempFile::new_in(&self.library.directory)?;
            let data = serde_json::to_vec_pretty(&out.entry)?;
            ensure!(
                data.len() <= 4_000_000,
                "Revision exceeds 4 MB · {}",
                out.path.display()
            );
            file.write_all(&data)?;
            file.as_file().sync_all()?;
            staged.push(file);
        }
        let mut written = 0;
        let result = (|| -> Result<()> {
            for (i, (file, out)) in staged.iter().zip(&self.outputs).enumerate() {
                self.library.recheck(&self.outputs, &self.outputs[..i])?;
                before_link(i)?;
                fs::hard_link(file.path(), &out.path)
                    .with_context(|| format!("Cannot publish {}", out.path.display()))?;
                written += 1;
            }
            self.library.recheck(&self.outputs, &self.outputs)?;
            for (file, out) in staged.iter().zip(&self.outputs) {
                ensure!(
                    same_file::is_same_file(file.path(), &out.path)?,
                    "Concurrent replacement · {}",
                    out.path.display()
                );
            }
            Ok(())
        })();
        if let Err(error) = result {
            let mut residuals = vec![];
            for (file, out) in staged.iter().zip(&self.outputs).take(written) {
                if matches!(out.path.try_exists(), Ok(false)) {
                    continue;
                }
                if !matches!(same_file::is_same_file(file.path(), &out.path), Ok(true))
                    || fs::remove_file(&out.path).is_err()
                {
                    residuals.push(out.path.display().to_string());
                }
            }
            ensure!(
                residuals.is_empty(),
                "{error:#} · Check remaining paths · {}",
                residuals.join(", ")
            );
            return Err(error);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> Result<(tempfile::TempDir, Library)> {
        let temp = tempfile::tempdir()?;
        let project = crate::fixture::empty_project("batch");
        let mut files = vec![];
        for (i, (value, package, power)) in [
            ("20k", "0805", 250),
            ("10k", "0603", 125),
            ("22k", "0603", 100),
            ("47k", "0603", 100),
            ("Red", "0603", 0),
        ]
        .into_iter()
        .enumerate()
        {
            let mut spec = generic::family(if power == 0 { "led" } else { "r" })
                .unwrap()
                .draft();
            spec.value = value.into();
            spec.package = package.into();
            spec.ratings.power_mw = power;
            let path = temp.path().join(format!("{i}.cfrev"));
            let mut e = capture(&project, spec, None, None)?;
            e.candidates.push(ManufacturerPart {
                manufacturer: "Example".into(),
                mpn: format!("candidate{i}"),
                ..Default::default()
            });
            e.identity.digest = e.digest()?;
            fs::write(&path, serde_json::to_vec(&e)?)?;
            files.push((path, e));
        }
        Ok((temp, Library::open(files)?))
    }
    #[test]
    fn transfer_without_project_choices_and_reopen() -> Result<()> {
        let (_tmp, lib) = setup()?;
        let mut drafts = lib.drafts();
        assert!(lib.review(&drafts)?.is_empty());
        let donor = &lib.sources[0].1;
        assert!(drafts[4].assign(donor).is_err());
        for d in &mut drafts[1..3] {
            d.assign(donor)?;
            d.spec.ratings.power_mw = 250;
        }
        let mut project = crate::fixture::empty_project("conflicting group");
        project.symbols.solutions.push(Solutions {
            id: design(&drafts[1].spec)?,
            revision: 1,
            choices: vec![Choice {
                part: donor.candidates[0].clone(),
                ..Default::default()
            }],
        });
        let before = project.clone();
        assert!(
            !capture(&project, drafts[1].spec.clone(), None, None)?
                .candidates
                .is_empty()
        );
        drafts.push(drafts[0].duplicate());
        let outputs = lib.review(&drafts)?;
        assert_eq!(outputs.len(), 3);
        assert!(outputs.iter().all(|o| o.entry.candidates.is_empty()));
        assert_eq!(outputs[2].entry.identity.number, 1);
        assert_ne!(
            outputs[2].entry.identity.family_id,
            donor.identity.family_id
        );
        lib.publish(&drafts, &outputs)?;
        assert_eq!(project, before);
        for (i, o) in outputs[..2].iter().enumerate() {
            let e = read(&o.path)?;
            let source = &lib.sources[i + 1].1;
            assert_eq!(e.spec.value, source.spec.value);
            assert_eq!(e.identity.family_id, source.identity.family_id);
            assert_eq!(e.parent.as_ref(), Some(&source.identity.digest));
            assert_eq!(e.models, donor.models);
            assert_eq!(e.spec.footprint()?, donor.spec.footprint()?);
            e.compare(&project, None)?;
        }
        assert!(Library::open(lib.sources.clone()).is_err());
        let next = Library::open(vec![(outputs[0].path.clone(), outputs[0].entry.clone())])?;
        let mut d = next.drafts();
        d[0].spec.value = "30k".into();
        let out = next.review(&d)?;
        next.publish(&d, &out)?;
        assert_eq!(read(&out[0].path)?.identity.number, 3);
        for (path, e) in lib.sources {
            assert_eq!(read(&path)?, e);
        }
        Ok(())
    }
    #[test]
    fn successor_moved_onto_another_source_refuses_publication() -> Result<()> {
        let (_tmp, lib) = setup()?;
        let mut drafts = lib.drafts();
        drafts[0].spec.value = "25k".into();
        let approved = lib.review(&drafts)?;
        let other = Library::open(vec![lib.sources[1].clone()])?;
        let mut changed = other.drafts();
        changed[0].spec.value = "27k".into();
        let outputs = other.review(&changed)?;
        other.publish(&changed, &outputs)?;
        fs::rename(&outputs[0].path, &lib.sources[0].0)?;
        let error = lib.publish(&drafts, &approved).unwrap_err();
        assert!(error.to_string().contains("Stale source"));
        assert!(!approved[0].path.exists());
        assert_eq!(read(&lib.sources[0].0)?, outputs[0].entry);
        Ok(())
    }
    #[test]
    fn concurrent_file_rollback_fork_and_retry() -> Result<()> {
        let (tmp, lib) = setup()?;
        let mut rows = lib.drafts();
        for d in &mut rows[..2] {
            d.spec.value = "39k".into();
        }
        let outputs = lib.review(&rows)?;
        let late = &outputs[1].path;
        assert!(
            Publication {
                library: &lib,
                outputs: outputs.clone()
            }
            .commit(|i| {
                if i == 1 {
                    fs::write(late, "concurrent")?;
                }
                Ok(())
            })
            .is_err()
        );
        assert!(!outputs[0].path.exists());
        assert_eq!(fs::read(late)?, b"concurrent");
        assert!(lib.publish(&rows, &outputs).is_err());
        fs::remove_file(late)?;
        let hidden = tmp.path().join(".fork.cfrev");
        let mut fork = outputs[0].entry.clone();
        fork.parent = Some("f".repeat(64));
        fork.identity.digest = fork.digest()?;
        fs::write(&hidden, serde_json::to_vec(&fork)?)?;
        assert!(lib.publish(&rows, &outputs).is_err());
        assert!(Library::open(vec![(hidden.clone(), fork)]).is_err());
        fs::remove_file(&hidden)?;
        let path = &lib.sources[0].0;
        let original = fs::read(path)?;
        fs::remove_file(path)?;
        assert!(lib.publish(&rows, &outputs).is_err());
        fs::write(path, serde_json::to_vec_pretty(&lib.sources[0].1)?)?;
        assert!(lib.publish(&rows, &outputs).is_err());
        fs::write(path, original)?;
        rows[0].spec.value = "40k".into();
        assert!(lib.publish(&rows, &outputs).is_err());
        rows[0].spec.value = "39k".into();
        lib.publish(&rows, &outputs)?;
        fs::copy(&outputs[0].path, &hidden)?;
        assert!(Library::open(vec![(outputs[0].path.clone(), outputs[0].entry.clone())]).is_err());
        Ok(())
    }
    #[test]
    fn array_transfer_uses_recipe_and_generated_geometry() -> Result<()> {
        let (_tmp, lib) = setup()?;
        let mut spec = lib.sources[0].1.spec.clone();
        spec.arrays = generic::array_preset(&spec.package)?;
        let mut alternate = spec.clone();
        alternate.arrays[0].width_um += 10;
        let project = crate::fixture::empty_project("arrays");
        let donor = capture(&project, alternate, None, None)?;
        let mut prior = capture(&project, spec, None, None)?;
        prior.candidates = lib.sources[0].1.candidates.clone();
        prior.identity.digest = prior.digest()?;
        let path = _tmp.path().join("array.cfrev");
        fs::write(&path, serde_json::to_vec(&prior)?)?;
        let parents = Library::open(vec![(path, prior.clone())])?;
        let mut batch = parents.drafts();
        batch[0].spec.package = "0603".into();
        assert_eq!(design(&batch[0].spec)?, design(&prior.spec)?);
        let out = parents.review(&batch)?;
        assert_eq!(out[0].entry.candidates, prior.candidates);
        parents.publish(&batch, &out)?;
        assert_eq!(read(&out[0].path)?.candidates, prior.candidates);
        assert_ne!(donor.models, prior.models);
        let mut rows = lib.drafts();
        for d in &mut rows[1..3] {
            d.assign(&prior)?;
            d.assign(&donor)?;
            assert_eq!(d.spec.arrays, donor.spec.arrays);
            assert_eq!(d.spec.footprint()?, donor.spec.footprint()?);
            assert_eq!(lib.revise(d)?.unwrap().entry.models, donor.models);
        }
        Ok(())
    }
}
