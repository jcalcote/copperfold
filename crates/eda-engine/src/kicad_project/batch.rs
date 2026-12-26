//! Group only explicitly selected designs. A project or root sheet may
//! own an explicit row without consuming it or excluding other owners.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{Hash, Hasher},
};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Group {
    pub index: usize,
    pub board: Option<PathBuf>,
    pub members: Vec<usize>,
    pub files: BTreeSet<PathBuf>,
}

pub fn groups(rows: &[(PathBuf, bool)]) -> Result<Vec<Group>> {
    let mut seen = HashMap::new();
    let mut paths = vec![];
    let mut kinds = vec![];
    for (path, standalone) in rows {
        let kind = Input::detect(path)?;
        ensure!(
            !standalone || kind != Input::Project,
            "Choose standalone only for loose documents"
        );
        ensure!(
            path.is_file() && !path.symlink_metadata()?.is_symlink(),
            "Choose a regular file at {}",
            path.display()
        );
        ensure!(
            seen.insert(same_file::Handle::from_path(path)?, paths.len())
                .is_none(),
            "Duplicate design {}. Remove the repeated row.",
            path.display()
        );
        paths.push(path.canonicalize()?);
        kinds.push(kind);
    }
    let mut roots = vec![];
    for (index, path) in paths.iter().enumerate() {
        let mut files: BTreeSet<_> = companions(path)?.into_iter().collect();
        let directory = path.parent().context("Missing source folder")?;
        if kinds[index] != Input::Board {
            let sheet = files
                .iter()
                .find(|p| legacy::ext(p, "sch") || legacy::ext(p, "kicad_sch"))
                .context("Missing schematic")?
                .clone();
            descendants(&sheet, directory, &mut files, &mut BTreeSet::new())
                .with_context(|| format!("Check sheets in {}", path.display()))?;
        }
        // A different name (especially in another directory) can resolve
        // relative sheet/model paths differently. Require explicit intent
        // rather than converting such a companion a second time by default.
        for member in &files {
            if member.try_exists()?
                && let Some(&i) = seen.get(&same_file::Handle::from_path(member)?)
            {
                ensure!(
                    paths[i] == *member || rows[i].1,
                    "{} aliases {} in {}. Remove the alias or mark the loose input standalone.",
                    paths[i].display(),
                    member.display(),
                    path.display()
                );
            }
        }
        roots.push(Group {
            index,
            files,
            board: None,
            members: vec![],
        });
    }
    // A selected child remains explicit if marked standalone. Otherwise
    // suppress it as a root even when it appeared before its parent.
    let mut groups = roots
        .iter()
        .filter(|g| {
            rows[g.index].1
                || kinds[g.index] == Input::Project
                || !roots
                    .iter()
                    .any(|r| r.index != g.index && r.files.contains(&paths[g.index]))
        })
        .cloned()
        .collect::<Vec<_>>();
    for (index, path) in paths.iter().enumerate() {
        if kinds[index] != Input::Board || rows[index].1 {
            continue;
        }
        let mut owners = groups.iter_mut().filter(|g| {
            g.index != index
                && (g.files.contains(path)
                    || (kinds[g.index] == Input::Schematic
                        && !rows[g.index].1
                        && paths[g.index].parent() == path.parent()
                        && paths[g.index].file_stem() == path.file_stem()))
        });
        if let Some(group) = owners.next() {
            ensure!(
                owners.next().is_none() && group.board.is_none(),
                "Ambiguous board owner for {}. Remove conflicting roots or mark standalone.",
                path.display()
            );
            if kinds[group.index] == Input::Schematic {
                group.board = Some(path.clone());
                group.files.insert(path.clone());
            }
            groups.retain(|g| g.index != index);
        }
    }
    for g in &mut groups {
        g.members = paths
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (i == g.index || (!rows[i].1 && g.files.contains(p))).then_some(i))
            .collect();
    }
    for (i, path) in paths.iter().enumerate() {
        ensure!(
            groups.iter().any(|g| g.members.contains(&i)),
            "Cannot assign {}. Mark standalone or remove it.",
            path.display()
        );
    }
    Ok(groups)
}

fn descendants(
    sheet: &Path,
    root: &Path,
    files: &mut BTreeSet<PathBuf>,
    visiting: &mut BTreeSet<PathBuf>,
) -> Result<()> {
    legacy::inside(root, sheet)?;
    let sheet = sheet
        .canonicalize()
        .with_context(|| format!("Missing sheet {}", sheet.display()))?;
    ensure!(
        sheet.starts_with(root)
            && visiting.insert(sheet.clone())
            && visiting.len() <= 64
            && files.len() <= 4098,
        "Unsafe, recursive or oversized sheet tree at {}",
        sheet.display()
    );
    let children = if legacy::ext(&sheet, "sch") {
        legacy::children(&legacy::read(&sheet)?)?
    } else {
        document(&sheet, "kicad_sch")?
            .children("sheet")
            .map(|s| Ok(property(s, "Sheetfile")?.to_owned()))
            .collect::<Result<Vec<_>>>()?
    };
    for link in children {
        ensure!(
            !link.is_empty()
                && !link.contains([':', char::from(92)])
                && Path::new(&link).is_relative(),
            "Unsafe sheet reference {link}"
        );
        let next = sheet
            .parent()
            .context("Missing sheet directory")?
            .join(link);
        legacy::inside(root, &next)?;
        let next = next
            .canonicalize()
            .with_context(|| format!("Missing child {} of {}", next.display(), sheet.display()))?;
        ensure!(
            !visiting.contains(&next),
            "Recursive child {}",
            next.display()
        );
        if files.insert(next.clone()) {
            descendants(&next, root, files, visiting)?
        }
    }
    visiting.remove(&sheet);
    Ok(())
}

// Track the reads of this synchronous conversion, including optional local
// references and installed models. Never enumerate unrelated folder contents.
#[derive(Clone, Default)]
pub(crate) struct Dependencies {
    files: BTreeMap<PathBuf, Option<Stamp>>,
    conflict: Option<PathBuf>,
}
#[derive(Clone, Serialize, PartialEq)]
struct Stamp {
    resolved: PathBuf,
    identity: u64,
    digest: [u8; 32],
}
fn stamp(path: &Path, data: &[u8]) -> Result<Stamp> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    same_file::Handle::from_path(path)?.hash(&mut h);
    Ok(Stamp {
        resolved: path.canonicalize()?,
        identity: h.finish(),
        digest: Sha256::digest(data).into(),
    })
}
thread_local! {
    static READS:RefCell<Option<Dependencies>>=const{RefCell::new(None)};
}
fn record(path: &Path, data: Option<&[u8]>) {
    READS.with_borrow_mut(|slot| {
        let Some(reads) = slot else { return };
        let Ok(absolute) = std::path::absolute(path) else {
            reads.conflict = Some(path.into());
            return;
        };
        let Ok(next) = data.map(|bytes| stamp(path, bytes)).transpose() else {
            reads.conflict = Some(absolute);
            return;
        };
        if let Some(old) = reads.files.insert(absolute.clone(), next.clone())
            && old != next
        {
            reads.conflict = Some(absolute)
        }
    });
}
pub(crate) fn observe(path: &Path, data: &[u8]) {
    record(path, Some(data))
}
pub(super) fn missing(path: &Path) {
    record(path, None)
}
impl Dependencies {
    pub(super) fn check(&self) -> Result<()> {
        ensure!(
            self.conflict.is_none(),
            "Source changed during analysis at {:?}. Rescan.",
            self.conflict
        );
        for (path, prior) in &self.files {
            let same = match prior {
                None => !path.try_exists()?,
                Some(old) => {
                    path.is_file()
                        && path.canonicalize()? == old.resolved
                        && stamp(path, &fs::read(path)?)? == *old
                }
            };
            ensure!(
                same,
                "{} changed. Return to General Options and rescan, or analyze the job again.",
                path.display()
            );
        }
        Ok(())
    }
}
impl Conversion {
    pub fn dependencies(&self) -> impl Iterator<Item = &PathBuf> {
        self.dependencies.files.keys().chain(
            self.dependencies
                .files
                .values()
                .flatten()
                .map(|s| &s.resolved),
        )
    }
    pub fn source_digest(&self) -> Result<String> {
        Ok(format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&self.dependencies.files)?)
        ))
    }
}

pub fn convert(
    design: Option<&Path>,
    board: Option<&Path>,
    only: bool,
    libraries: &[PathBuf],
    prior: Prior<'_>,
) -> Result<(eda_model::ProjectState, Conversion)> {
    ensure!(
        board.is_none() || design.is_some() && !only,
        "Pair requires both documents and full conversion"
    );
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            READS.take();
        }
    }
    let _reset = Reset;
    READS.set(Some(Dependencies::default()));
    if let Some(path) = design
        && legacy::ext(path, "kicad_pro")
    {
        let dru = path.with_extension("kicad_dru");
        if !only && !dru.exists() {
            missing(&dru)
        }
        for file in companions(path)? {
            if !file.exists() {
                missing(&file)
            }
        }
    }
    let (state, mut report) =
        kicad::selection::convert_group(design, board, only, libraries, prior)?;
    report.dependencies = READS.take().unwrap();
    report.verify_sources()?;
    Ok((state, report))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(dir: &Path) -> Result<PathBuf> {
        for entry in
            fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules"))?
        {
            let entry = entry?;
            fs::copy(entry.path(), dir.join(entry.file_name()))?;
        }
        Ok(dir.join("Dual.kicad_pro"))
    }
    #[test]
    fn aliases_require_explicit_standalone_even_before_owner() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let project = fixture(dir.path())?;
        for member in ["Dual.kicad_pcb", "Dual.kicad_sch", "Channel.kicad_sch"] {
            let alias = dir.path().join(format!("Alias{member}"));
            fs::hard_link(dir.path().join(member), &alias)?;
            let mut rows = [(alias, false), (project.clone(), false)];
            assert!(groups(&rows).unwrap_err().to_string().contains("aliases"));
            rows.reverse();
            assert!(
                groups(&rows)
                    .unwrap_err()
                    .to_string()
                    .contains("standalone")
            );
            rows[1].1 = true;
            assert_eq!(groups(&rows)?.len(), 2);
        }
        Ok(())
    }
    #[test]
    fn explicit_descendant_owned_by_both_until_removed() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = fixture(dir.path())?.with_extension("kicad_sch");
        let second = dir.path().join("Other.kicad_sch");
        fs::copy(&root, &second)?;
        let child = dir.path().join("Channel.kicad_sch");
        let mut rows = vec![(child.clone(), false), (root, false), (second, false)];
        let result = groups(&rows)?;
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].members, [0, 1]);
        assert_eq!(result[1].members, [0, 2]);
        rows[0].1 = true;
        assert_eq!(groups(&rows)?.len(), 3);
        rows[0].1 = false;
        assert_eq!(groups(&rows[..2])?.len(), 1);
        assert_eq!(groups(&rows[..1])?[0].index, 0);
        fs::remove_file(child)?;
        assert!(groups(&rows[1..]).is_err());
        Ok(())
    }
    #[test]
    fn legacy_membership_does_not_need_symbol_resolution() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let child = dir.path().join("C.sch");
        let root = dir.path().join("R.sch");
        let header =
            "EESchema Schematic File Version 4\n$Descr A4 11693 8268\nSheet 1 1\n$EndDescr\n";
        fs::write(&child, format!("{header}$EndSCHEMATC\n"))?;
        fs::write(
            &root,
            format!(
                "{header}$Sheet\nS 100 100 200 200\nU 12345432\nF0 \"C\" 50\nF1 \"C.sch\" 50\n$EndSheet\n$EndSCHEMATC\n"
            ),
        )?;
        assert_eq!(groups(&[(child, false), (root, false)])?[0].members, [0, 1]);
        Ok(())
    }
    #[test]
    fn pairing_is_explicit_and_uses_no_sibling_settings() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let project = fixture(dir.path())?;
        let sheet = project.with_extension("kicad_sch");
        let pcb = project.with_extension("kicad_pcb");
        let mut rows = vec![(pcb.clone(), false), (sheet.clone(), false)];
        assert_eq!(groups(&rows)?[0].board, Some(pcb.canonicalize()?));
        rows.push((project.clone(), false));
        assert_eq!(groups(&rows)?[0].members, [0, 1, 2]);
        rows.pop();
        rows[1].1 = true;
        assert_eq!(groups(&rows)?.len(), 2);
        fs::write(&project, "bad")?;
        fs::write(project.with_extension("kicad_dru"), "bad")?;
        let (_, report) = convert(Some(&sheet), Some(&pcb), false, &[], Prior::Automatic)?;
        assert!(
            report.comparison_available
                && report.matching_groups > 0
                && report.board_summary.is_some()
        );
        for dependency in report.dependencies() {
            assert!(!same_file::is_same_file(dependency, &project)?);
        }
        fs::write(dir.path().join("Channel.kicad_sch"), "invalid")?;
        assert!(report.verify_sources().is_err());
        Ok(())
    }
}
