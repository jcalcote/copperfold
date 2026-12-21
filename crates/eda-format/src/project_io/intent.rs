//! A journal is evidence, never authority to access an arbitrary path.
use super::*;
use crate::recovery::{safe, timeline::checked_revision};
use anyhow::{Context, Result, ensure};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    operation: Id,
    entries: Vec<SaveEntry>,
    #[serde(default)]
    binding: Option<Binding>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    manifest: String,
    target: String,
    checksum: String,
}
fn checksum(intent: &SaveIntent, manifest: &str, target: &str) -> Result<String> {
    Ok(digest(&serde_json::to_vec(&(intent, manifest, target))?))
}
pub(super) fn encode(path: &Path, intent: &SaveIntent, pending: &[Pending]) -> Result<Vec<u8>> {
    let manifest = path
        .file_name()
        .and_then(|s| s.to_str())
        .context("Manifest filename")?
        .to_owned();
    let target = if let Some(item) = pending.iter().find(|i| i.kind.is_none()) {
        String::from_utf8(item.bytes.clone())?
    } else {
        fs::read_to_string(path)?
    };
    let checksum = checksum(intent, &manifest, &target)?;
    Ok(serde_json::to_vec_pretty(&Journal {
        operation: intent.operation,
        entries: intent.entries.clone(),
        binding: Some(Binding {
            manifest,
            target,
            checksum,
        }),
    })?)
}
fn ordinary(path: &Path) -> Result<()> {
    safe(path)?;
    if path.try_exists()? {
        let meta = path.metadata()?;
        ensure!(meta.is_file(), "Not a regular file · {}", path.display());
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            ensure!(meta.nlink() == 1, "Aliased file · {}", path.display());
        }
    }
    Ok(())
}
fn revision(path: &Path, id: Id, bytes: &[u8], manifest: bool) -> Result<u64> {
    if manifest {
        let m = parse_project(std::str::from_utf8(bytes)?)?;
        ensure!(m.id == id, "Wrong manifest owner");
        Ok(m.revision)
    } else {
        checked_revision(path, id, bytes)
    }
}
pub struct Prior {
    pub files: BTreeMap<String, Vec<u8>>,
    pub evidence: BTreeMap<String, PathBuf>,
    pub legacy: bool,
}
struct Checked {
    legacy: bool,
    rows: Vec<RecoveryItem>,
    prior: Result<Prior>,
}
fn read(path: &Path) -> Result<Option<Checked>> {
    let path = std::path::absolute(path)?;
    let root = path.parent().context("Project folder")?;
    let journal = root.join(".eda/save-all.intent");
    if !journal.try_exists()? && !journal.is_symlink() {
        return Ok(None);
    }
    ordinary(&journal)?;

    ordinary(&path)?;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .context("Manifest name")?;
    let j: Journal = serde_json::from_slice(&fs::read(journal)?).context("invalid intent")?;
    let intent = SaveIntent {
        operation: j.operation,
        entries: j.entries,
    };
    ensure!(
        !intent.operation.is_nil() && !intent.entries.is_empty(),
        "Empty or invalid operation"
    );
    let legacy = j.binding.is_none();
    let mut names = HashSet::new();
    let mut ids = HashSet::new();
    let valid = |s: &str| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    };
    for e in &intent.entries {
        ensure!(
            !e.document_id.is_nil()
                && names.insert(e.path.to_lowercase())
                && ids.insert(e.document_id)
                && !e.path.contains(['\\', ':'])
                && e.path.split('/').all(|s| !matches!(s, "" | "." | ".."))
                && e.prior_hash.as_ref() != Some(&e.target_hash)
                && valid(&e.target_hash)
                && e.prior_hash.as_deref().is_none_or(valid)
                && e.prior_hash.is_some() == e.prior_revision.is_some()
                && e.target_revision < u64::MAX
                && e.prior_revision != Some(u64::MAX),
            "Invalid or duplicate intent entry · {}",
            e.path
        );
    }
    let entry = |s: &str| intent.entries.iter().find(|e| e.path == s);
    let current = fs::read(&path)?;
    let manifest_entry = entry(name);
    let target = if let Some(b) = j.binding {
        ensure!(
            b.manifest == name && checksum(&intent, name, &b.target)? == b.checksum,
            "Intent owner or contents changed"
        );
        if let Some(e) = manifest_entry {
            ensure!(
                digest(b.target.as_bytes()) == e.target_hash,
                "Manifest digest mismatch"
            );
        } else {
            ensure!(
                current == b.target.as_bytes(),
                "Manifest changed since intent"
            )
        }
        parse_project(&b.target)?
    } else {
        parse_project(std::str::from_utf8(&current)?)?
    };
    if manifest_entry.is_some_and(|e| e.prior_hash.is_none()) {
        ensure!(
            target
                .documents
                .iter()
                .all(|d| entry(&d.path).is_some_and(|e| e.prior_hash.is_none())),
            "Incomplete initial publication"
        )
    }
    for d in &target.documents {
        ensure!(
            kind(Path::new(&d.path)) == Some(d.kind),
            "Wrong document type · {}",
            d.path
        );
        ordinary(&root.join(&d.path))?;
    }
    let mut rows = vec![];
    for e in &intent.entries {
        let p = root.join(&e.path);
        let manifest = e.path == name;
        if manifest {
            ensure!(
                e.document_id == target.id && (legacy || e.target_revision == target.revision),
                "Wrong manifest owner or revision"
            );
        } else {
            ensure!(
                target
                    .documents
                    .iter()
                    .any(|d| d.id == e.document_id && d.path == e.path),
                "Unknown intent member · {}",
                e.path
            );
        }
        ordinary(&p)?;
        let state = match fs::read(&p) {
            Ok(bytes) => {
                let h = digest(&bytes);
                let prior = e.prior_hash.as_ref() == Some(&h);
                if h == e.target_hash || prior {
                    let actual = revision(&p, e.document_id, &bytes, manifest)
                        .with_context(|| e.path.clone())?;
                    ensure!(
                        (!prior || Some(actual) == e.prior_revision)
                            && (h != e.target_hash || actual == e.target_revision),
                        "Revision mismatch · {}",
                        e.path
                    );
                    if h == e.target_hash {
                        "target"
                    } else {
                        "prior"
                    }
                } else {
                    "changed"
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => "missing",
            Err(err) => anyhow::bail!("Unreadable {} · {err}", p.display()),
        };
        rows.push(RecoveryItem {
            document_id: e.document_id,
            path: e.path.clone(),
            state,
            prior_revision: e.prior_revision,
            target_revision: e.target_revision,
        });
    }
    let prior = (|| -> Result<Prior> {
        let mut files = BTreeMap::new();
        let mut evidence = BTreeMap::new();
        let mut obtain = |relative: &str, id: Id, m: &eda_model::Manifest| -> Result<Vec<u8>> {
            let p = root.join(relative);
            ordinary(&p)?;
            let Some(e) = entry(relative) else {
                return fs::read(&p).with_context(|| relative.to_owned());
            };
            let hash = e.prior_hash.as_ref().context("Missing prior hash")?;
            let dir = history::member_dir(root, m, id)?;
            safe(&dir)?;
            for candidate in std::iter::once(p.clone()).chain(history::retained_in(&dir)?) {
                if ordinary(&candidate).is_ok()
                    && candidate.is_file()
                    && let Ok(bytes) = fs::read(&candidate)
                    && digest(&bytes) == *hash
                {
                    ensure!(
                        Some(revision(&p, id, &bytes, relative == name)?) == e.prior_revision,
                        "Prior revision mismatch · {relative}"
                    );
                    evidence.insert(relative.to_owned(), candidate);
                    return Ok(bytes);
                }
            }
            anyhow::bail!("Missing verified prior bytes for {relative}")
        };
        let bytes = obtain(name, target.id, &target)?;
        let old = parse_project(std::str::from_utf8(&bytes)?)?;
        ensure!(old.id == target.id, "Wrong prior manifest");
        files.insert(name.to_owned(), bytes);
        for e in &intent.entries {
            if e.path != name {
                let before = old
                    .documents
                    .iter()
                    .find(|d| d.id == e.document_id || d.path.eq_ignore_ascii_case(&e.path));
                ensure!(
                    match before {
                        Some(d) => e.prior_hash.is_some() && target.documents.contains(d),
                        None => e.prior_hash.is_none() && manifest_entry.is_some(),
                    },
                    "Prior membership mismatch · {}",
                    e.path
                );
            }
        }
        for d in &target.documents {
            ensure!(
                old.documents.contains(d) || entry(&d.path).is_some(),
                "Missing intent entry · {}",
                d.path
            );
        }
        for d in &old.documents {
            let bytes = obtain(&d.path, d.id, &old)?;
            files.insert(d.path.clone(), bytes);
        }
        recovery_snapshot(old, &files)?;
        Ok(Prior {
            files,
            evidence,
            legacy,
        })
    })();
    if rows.iter().all(|r| r.state == "target") {
        if manifest_entry.is_none_or(|e| e.prior_hash.is_some())
            && let Err(e) = &prior
        {
            anyhow::bail!("Unverified completion · {e:#}")
        }
        decode_snapshot(target, Some(root), false, |_| Ok(None))?;
    }
    Ok(Some(Checked {
        legacy,
        rows,
        prior,
    }))
}
pub(super) fn interrupted(e: anyhow::Error) -> FormatError {
    FormatError::InterruptedSave(format!("Invalid save intent · {e:#}"))
}
// Observed target rows alone cannot establish that a legacy journal
// includes every write. Leave the original intact for explicit recovery.
pub(super) fn writable_intent(path: &Path) -> Result<Option<Vec<RecoveryItem>>, FormatError> {
    let Some(checked) = read(path).map_err(interrupted)? else {
        return Ok(None);
    };
    if checked.legacy {
        return Err(FormatError::InterruptedSave(format!(
            "Legacy journal {} cannot establish complete membership. Preserve it and review recovery candidates before opening a copy.",
            path.with_file_name(".eda/save-all.intent").display()
        )));
    }
    Ok(Some(checked.rows))
}
pub fn inspect_save_intent(path: &Path) -> Result<Option<Vec<RecoveryItem>>, FormatError> {
    Ok(read(path).map_err(interrupted)?.map(|c| c.rows))
}
pub fn prior_files(path: &Path) -> Result<Prior> {
    read(path)?.context("No save intent")?.prior
}
