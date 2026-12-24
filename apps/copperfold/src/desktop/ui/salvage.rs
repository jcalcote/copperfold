//! Offline recovery is independent of an editor session. Validate each
//! alternative against a complete project and publish only a reviewed copy.
use super::{
    startup,
    templates::storage::{Preview, Snapshot, check_support, excluded},
};
use anyhow::{Context, Result, ensure};
use eda_engine::{
    commands::{attachments, rename},
    release,
    vcs::Repo,
};
use eda_format::{
    manifest, project_io,
    recovery::{self, Source, safe, timeline},
};
use eda_model::Id;
use same_file::Handle;
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Serialize)]
pub struct Report {
    #[serde(skip)]
    selected: Option<String>,
    pub diagnostics: Vec<String>,
    pub candidates: Vec<Choice>,
}
#[derive(Serialize)]
pub struct Choice {
    pub token: String,
    pub title: String,
    pub files: Vec<String>,
    #[serde(skip)]
    data: BTreeMap<String, Vec<u8>>,
}
struct Inputs {
    data: BTreeMap<String, Vec<u8>>,
    stamps: BTreeMap<PathBuf, String>,
    budget: u64,
}
fn identity(path: &Path) -> Result<String> {
    Ok(eda_session::ipc::file_identity(&Handle::from_path(path)?).to_string())
}
impl Inputs {
    fn read(&mut self, path: &Path) -> Result<Vec<u8>> {
        safe(path)?;
        let snapshot =
            Snapshot::read(path, &mut self.budget).with_context(|| path.display().to_string())?;
        self.stamps.insert(path.into(), snapshot.fingerprint()?);
        for parent in path.ancestors().skip(1) {
            if self.stamps.contains_key(parent) {
                break;
            }
            self.stamps.insert(parent.into(), identity(parent)?);
        }
        Ok(snapshot.bytes)
    }
    fn build(
        project: &Path,
        selection: Option<(&Source, &str, Option<&Path>, Vec<u8>)>,
    ) -> Result<Choice> {
        let root = project.parent().unwrap();
        let name = project
            .file_name()
            .unwrap()
            .to_str()
            .context("Invalid manifest name")?;
        let mut inputs = Self {
            data: BTreeMap::new(),
            stamps: BTreeMap::new(),
            budget: 256 * 1024 * 1024,
        };
        let mut evidence = BTreeMap::new();
        let current = inputs.read(project)?;
        let journal = root.join(".eda/save-all.intent");
        if selection.is_none() {
            inputs.read(&journal)?;
        }
        let (title, legacy_title) = if let Some((source, label, path, bytes)) = selection {
            let rev = timeline::checked_revision(&source.path, source.id, &bytes)?;
            let relative = source
                .path
                .strip_prefix(root)?
                .to_str()
                .context("Invalid member")?
                .replace('\\', "/");
            if let Some(p) = path {
                inputs.read(p)?;
            }
            inputs.data.insert(name.to_owned(), current);
            inputs.data.insert(relative.clone(), bytes);
            evidence.insert(
                relative.clone(),
                "selected salvage · lineage and save time uncertain".to_string(),
            );
            // Keep the original token input so an already reviewed CLI
            // selection survives the change to a font-independent separator.
            let member = format!("{relative} · revision {rev}");
            (
                format!("{label} · {member}"),
                Some(format!("{label} → {member}")),
            )
        } else {
            let prior = project_io::prior_files(project)?;
            for (n, p) in prior.evidence {
                if p != project {
                    ensure!(
                        inputs.read(&p)? == prior.files[&n],
                        "Prior bytes changed · {n}"
                    );
                }
                evidence.insert(n, format!("prior SHA-256 · {}", p.display()));
            }
            inputs.data = prior.files;
            let title = if prior.legacy {
                "Prior copy · legacy intent cannot prove original owner or complete entry list"
            } else {
                "Prior copy · pre-save hashes"
            }
            .to_string();
            (title, None)
        };
        let m = manifest::parse_project(std::str::from_utf8(&inputs.data[name])?)?;
        for d in &m.documents {
            let path = root.join(&d.path);
            ensure!(
                attachments::kind(&path) == Some(d.kind),
                "Wrong document type · {}",
                d.path
            );
            safe(&path)?;
            if path.try_exists()? {
                let current = inputs.read(&path)?;
                if !evidence.contains_key(&d.path) {
                    inputs.data.insert(d.path.clone(), current);
                }
            } else {
                ensure!(evidence.contains_key(&d.path), "Missing {}", d.path);
            }
            timeline::checked_revision(&path, d.id, &inputs.data[&d.path])
                .with_context(|| d.path.clone())?;
            eda_session::local_history::validate_payload(&path, &inputs.data[&d.path])?;
        }
        let state = project_io::recovery_snapshot(m, &inputs.data)?;
        let mut required = state
            .manifest
            .attachments
            .values()
            .cloned()
            .collect::<Vec<_>>();
        for (job, _) in release::jobs(&state) {
            required.extend(job.copies)
        }
        for item in fs::read_dir(root)? {
            let path = item?.path();
            if path
                .extension()
                .is_some_and(|e| eda_format::native::SIMULATION.matches(e))
            {
                required.push(
                    path.file_name()
                        .unwrap()
                        .to_str()
                        .context("Setup name")?
                        .to_owned(),
                )
            }
        }
        for n in required {
            if inputs.data.contains_key(&n) {
                continue;
            }
            release::check_names(std::slice::from_ref(&n))?;
            check_support(&n)?;
            ensure!(!n.split('/').any(excluded), "Excluded dependency · {n}");
            let bytes = inputs.read(&root.join(&n))?;
            inputs.data.insert(n, bytes);
        }
        release::check_names(&inputs.data.keys().cloned().collect::<Vec<_>>())?;
        release::check_source_assets(
            &state,
            inputs
                .data
                .iter()
                .filter(|(n, _)| eda_format::native::SIMULATION.accepts(n))
                .map(|(n, b)| (n.as_str(), b.as_slice())),
        )?;
        for n in inputs.data.keys() {
            let path = root.join(n);
            for dir in path.ancestors().skip(1).take_while(|p| *p != root) {
                for marker in [".git", ".svn", ".hg"] {
                    ensure!(!dir.join(marker).try_exists()?, "Nested repository · {n}")
                }
            }
        }
        let files = inputs
            .data
            .iter()
            .map(|(n, b)| {
                format!(
                    "{n} · {} · {}",
                    evidence
                        .get(n)
                        .map_or("current disk, possibly a different save", String::as_str),
                    recovery::digest(b)
                )
            })
            .collect::<Vec<_>>();
        let pcb = &state.pcb;
        let details = format!(
            " · PCB r{} · {} components, {} tracks, {} vias",
            pcb.revision,
            pcb.components.len(),
            pcb.tracks.len(),
            pcb.vias.len()
        );
        let token_title = format!("{}{details}", legacy_title.as_ref().unwrap_or(&title));
        let token = recovery::digest(&serde_json::to_vec(&(token_title, &files, inputs.stamps))?);
        let title = format!("{title}{details}");
        Ok(Choice {
            token,
            title,
            files,
            data: inputs.data,
        })
    }
}
fn temp_name(path: &Path, leaf: &str) -> bool {
    path.file_name()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix('.'))
        .and_then(|s| s.strip_suffix(".tmp"))
        .is_some_and(|s| {
            let id = s.strip_prefix(&format!("{leaf}.")).unwrap_or(s);
            matches!(id.len(), 32 | 36) && Id::parse_str(id).is_ok()
        })
}
fn timestamp(path: &Path) -> String {
    path.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(super::project_picker::local_date)
        .unwrap_or_default()
}
impl Report {
    fn attempt(&mut self, label: &str, attempt: impl FnOnce() -> Result<Choice>) {
        match attempt() {
            Ok(mut c) => {
                if self.selected.as_ref() != Some(&c.token) {
                    c.data.clear();
                }
                self.candidates.push(c)
            }
            Err(e) => {
                // A commit can touch several members. Trying each of them
                // may fail on the same absent peer in the complete snapshot.
                let diagnostic = format!("{label} · {e:#}");
                if !self.diagnostics.contains(&diagnostic) {
                    self.diagnostics.push(diagnostic);
                }
            }
        }
    }
    fn scratch(&mut self, scratch: &Path) -> Result<()> {
        safe(scratch)?;
        if scratch.try_exists()? {
            for e in fs::read_dir(scratch)? {
                let path = e?.path();
                if path.extension().is_some_and(|s| s == "cfb") {
                    self.diagnostics
                        .push(format!("Unbound scratch · excluded · {}", path.display()));
                }
            }
        }
        Ok(())
    }
    fn scan(&mut self, project: &Path) -> Result<()> {
        let root = project.parent().unwrap();
        let scratch = root.join(".eda/tmp");
        if let Err(e) = self.scratch(&scratch) {
            self.diagnostics
                .push(format!("Cannot inspect {} · {e:#}", scratch.display()));
        }
        let m = manifest::parse_project(&fs::read_to_string(project)?)?;
        // Resolve an unqualified UUID temporary file once, across its sibling
        // members. Failed probes against other document types are not errors.
        let mut short = BTreeMap::<PathBuf, Option<Id>>::new();
        let mut git_errors = std::collections::BTreeSet::new();
        let (slots, issues) = recovery::catalog_report()
            .unwrap_or_else(|e| (vec![], vec![format!("Recovery catalog · {e:#}")]));
        self.diagnostics.extend(issues);
        for d in &m.documents {
            let path = root.join(&d.path);

            safe(&path)?;
            let source = Source {
                project: Some(project.into()),
                path: path.clone(),
                id: d.id,
                revision: 0,
            };
            let leaf = source.leaf()?;
            let mut paths = vec![];
            if let Ok(dir) = fs::read_dir(path.parent().unwrap()) {
                for item in dir {
                    let p = item?.path();
                    if temp_name(&p, "") {
                        let owner = short.entry(p.clone()).or_insert_with(|| {
                            let candidate =
                                Snapshot::read(&p, &mut (256 * 1024 * 1024)).and_then(|snap| {
                                    m.documents
                                        .iter()
                                        .find_map(|doc| {
                                            let member = root.join(&doc.path);
                                            (member.parent() == p.parent()
                                                && timeline::checked_revision(
                                                    &member,
                                                    doc.id,
                                                    &snap.bytes,
                                                )
                                                .is_ok())
                                            .then_some(doc.id)
                                        })
                                        .context("Invalid data or no matching sibling identity")
                                });
                            match candidate {
                                Ok(id) => Some(id),
                                Err(e) => {
                                    self.diagnostics.push(format!(
                                        "Temporary file · {} · {} · {e:#}",
                                        timestamp(&p),
                                        p.display()
                                    ));
                                    None
                                }
                            }
                        });
                        if *owner == Some(d.id) {
                            paths.push((p, true))
                        }
                    } else if temp_name(&p, leaf) {
                        paths.push((p, true))
                    } else if d.kind == eda_model::DocumentKind::Pcb
                        && p.extension().is_some_and(|s| s == "tmp")
                        && !m.documents.iter().any(|doc| {
                            let sibling = root.join(&doc.path);
                            sibling.parent() == p.parent()
                                && sibling
                                    .file_name()
                                    .and_then(|s| s.to_str())
                                    .is_some_and(|name| temp_name(&p, name))
                        })
                    {
                        self.diagnostics
                            .push(format!("Unrelated temporary file · {}", p.display()))
                    }
                }
            }
            paths.extend(
                timeline::offline(&source, &m, &mut self.diagnostics)
                    .into_iter()
                    .map(|p| (p, false)),
            );
            paths.sort_by_key(|(p, temp)| {
                (
                    !*temp,
                    p.extension().is_some_and(|s| s == "bak"),
                    std::cmp::Reverse(p.metadata().and_then(|m| m.modified()).ok()),
                )
            });
            for (p, temp) in paths {
                let label = format!(
                    "{} · {} · {}",
                    if temp {
                        "Temporary file"
                    } else if p.extension().is_some_and(|s| s == "bak") {
                        "Local History"
                    } else {
                        "History ZIP"
                    },
                    timestamp(&p),
                    p.display()
                );
                self.attempt(&label, || {
                    let bytes = Snapshot::read(&p, &mut (256 * 1024 * 1024))?.bytes;
                    let data = if temp {
                        bytes
                    } else {
                        timeline::offline_bytes(&source, &p, &bytes)?
                    };
                    Inputs::build(project, Some((&source, &label, Some(&p), data)))
                })
            }
            for slot in slots
                .iter()
                .filter(|s| s.project == source.project && s.id == d.id && s.original == path)
            {
                let label = format!(
                    "Auto Save · {} · {}",
                    timestamp(&slot.path),
                    slot.path.display()
                );
                self.attempt(&label, || {
                    let bytes = slot.read()?;
                    ensure!(
                        timeline::checked_revision(&path, d.id, &bytes)? == slot.revision,
                        "Wrong slot revision"
                    );
                    Inputs::build(project, Some((&source, &label, Some(&slot.path), bytes)))
                });
            }
            let repo = Repo::new(project);
            match repo.timeline(&path) {
                Err(e) => {
                    git_errors.insert(format!("Git · {e:#}"));
                }
                Ok(revs) => {
                    for rev in revs {
                        let date = SystemTime::UNIX_EPOCH
                            .checked_add(std::time::Duration::from_secs(rev.time))
                            .and_then(super::project_picker::local_date)
                            .unwrap_or_default();
                        let label = format!("Git · {date} · {}", rev.hash);
                        self.attempt(&label, || {
                            Inputs::build(
                                project,
                                Some((&source, &label, None, repo.file_revision(&rev)?)),
                            )
                        });
                    }
                }
            }
        }
        self.diagnostics.extend(git_errors);
        Ok(())
    }
}
pub struct Recovery {
    project: PathBuf,
    _lock: eda_session::owner::ProjectLock,
    lock: Handle,
}
impl Recovery {
    pub fn new(project: &Path) -> Result<Self> {
        let project = std::path::absolute(project)?;
        safe(&project)?;
        ensure!(
            project.is_file(),
            "Missing manifest · {}",
            project.display()
        );
        let path = project.with_file_name(".eda/owner.lock");
        safe(&path)?;
        let lock = eda_session::owner::lock_project(&project)?;
        let this = Self {
            project,
            _lock: lock,
            lock: Handle::from_path(path)?,
        };
        this.check()?;
        Ok(this)
    }
    fn check(&self) -> Result<()> {
        let p = &self.project;
        safe(p)?;
        ensure!(
            p.is_file() && self.lock == Handle::from_path(p.with_file_name(".eda/owner.lock"))?,
            "Source or lock changed"
        );
        rename::check_intent(p)?;
        ensure!(!attachments::pending(p), "Interrupted membership operation");
        Ok(())
    }
    pub fn report(&self) -> Report {
        self.collect(None)
    }
    fn collect(&self, selected: Option<String>) -> Report {
        let mut r = Report {
            selected,
            diagnostics: vec![],
            candidates: vec![],
        };
        match project_io::inspect_save_intent(&self.project) {
            Ok(Some(items)) => {
                for i in items {
                    r.diagnostics.push(format!(
                        "{} · {} · intended revision {}",
                        i.path, i.state, i.target_revision
                    ));
                }
                r.attempt("Prior copy", || Inputs::build(&self.project, None))
            }
            Ok(None) => r.diagnostics.push("No save intent".into()),
            Err(e) => r.diagnostics.push(format!(
                "{} · {e}",
                self.project
                    .with_file_name(".eda/save-all.intent")
                    .display()
            )),
        }
        if let Err(e) = r.scan(&self.project) {
            r.diagnostics.push(format!("{e:#}"));
        }
        r
    }
    pub fn extract(&self, folder: &Path, token: Option<&str>) -> Result<PathBuf> {
        let folder = std::path::absolute(folder)?;
        safe(&folder)?;
        let parent = folder.parent().context("Missing destination parent")?;
        let anchor = Handle::from_path(parent)?;
        let check = || -> Result<()> {
            self.check()?;
            safe(&folder)?;
            ensure!(
                Handle::from_path(parent)? == anchor
                    && !parent
                        .canonicalize()?
                        .starts_with(self.project.parent().unwrap().canonicalize()?),
                "Choose an unchanged location outside the source"
            );
            release::available(&folder)?;
            Ok(())
        };
        check()?;
        let select = || -> Result<Choice> {
            if let Some(t) = token {
                self.collect(Some(t.to_owned()))
                    .candidates
                    .into_iter()
                    .find(|c| c.token == t)
                    .context("Source or candidate changed. Review again.")
            } else {
                Inputs::build(&self.project, None)
            }
        };
        let choice = select()?;
        let path = folder.join(self.project.file_name().unwrap());
        startup::stage_files(
            &path,
            |staged| {
                Ok(choice
                    .data
                    .into_iter()
                    .map(|(n, b)| (staged.with_file_name(n), b))
                    .collect())
            },
            |staged| {
                Preview::live(staged)?.verify()?;
                ensure!(
                    choice.token == select()?.token,
                    "Source changed during recovery"
                );
                check()
            },
        )?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn git_salvage_reports_each_commit_failure_once_and_keeps_candidates() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let project = dir.path().join("test.edaproj");
        let state = eda_engine::fixture::power_io();
        project_io::save_all(&project, &state)?;
        let git = |args: &[&str]| -> Result<()> {
            let result = std::process::Command::new("git")
                .current_dir(dir.path())
                .args([
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=fixture@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .output()?;
            ensure!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            Ok(())
        };
        git(&["init"])?;
        for d in &state.manifest.documents {
            git(&["add", "--", &d.path])?;
        }
        git(&["commit", "-m", "Initial"])?;
        let mut next = state.clone();
        next.pcb.revision += 1;
        next.symbols.revision += 1;
        next.footprints.revision += 1;
        project_io::save_all(&project, &next)?;
        git(&["commit", "-am", "Updated"])?;
        fs::remove_file(project.with_file_name("power_io.cfpcb"))?;
        let report = Recovery::new(&project)?.report();
        let messages = report
            .diagnostics
            .iter()
            .filter(|d| d.starts_with("Git ·") && d.contains("Missing power_io.cfpcb"))
            .collect::<Vec<_>>();
        assert_eq!(messages.len(), 2, "{:?}", report.diagnostics);
        assert_ne!(messages[0], messages[1]);
        let choices = report
            .candidates
            .iter()
            .filter(|c| c.title.starts_with("Git ·"))
            .collect::<Vec<_>>();
        assert_eq!(choices.len(), 2);
        assert!(
            choices.iter().all(
                |c| c.title.contains(" · power_io.cfpcb · revision ") && !c.title.contains('→')
            )
        );
        assert_ne!(choices[0].token, choices[1].token);
        Ok(())
    }

    #[test]
    fn mixed_salvage_rechecks_snapshot_and_publishes_only_a_complete_copy() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let project = dir.path().join("source/test.edaproj");
        let state = eda_engine::fixture::power_io();
        project_io::save_all(&project, &state)?;
        let d = state
            .manifest
            .documents
            .iter()
            .find(|d| d.kind == eda_model::DocumentKind::Pcb)
            .unwrap();
        let path = project.with_file_name(&d.path);
        let tmp = path.with_file_name(format!(".{}.tmp", Id::new_v4()));
        fs::copy(&path, &tmp)?;
        fs::write(
            path.with_file_name(format!(".{}.{}.tmp", d.path, Id::new_v4())),
            b"short",
        )?;
        fs::write(&path, b"broken")?;
        let journal = project.with_file_name(".eda/save-all.intent");
        fs::write(&journal, b"bad")?;
        let run = Recovery::new(&project)?;
        assert!(Recovery::new(&project).is_err());
        let report = run.report();
        assert_eq!(report.candidates.len(), 1, "{:?}", report.diagnostics);
        assert!(report.diagnostics.len() >= 2);
        assert!(
            !report
                .diagnostics
                .iter()
                .any(|s| s.contains(tmp.to_str().unwrap()))
        );
        assert!(
            report
                .diagnostics
                .iter()
                .filter(|s| s.starts_with("Git ·"))
                .count()
                <= 1
        );
        let token = &report.candidates[0].token;
        let dest = dir.path().join("out");
        assert!(run.extract(dir.path(), Some(token)).is_err());
        assert!(
            run.extract(&project.with_file_name("inside"), Some(token))
                .is_err()
        );
        fs::write(&path, b"changed")?;
        assert!(run.extract(&dest, Some(token)).is_err());
        assert!(!dest.exists());
        let report = run.report();
        fs::remove_file(&journal)?;
        fs::create_dir(&journal)?;
        let scratch = project.with_file_name(".eda/tmp");
        if scratch.exists() {
            fs::remove_dir(&scratch)?;
        }
        fs::write(&scratch, b"not a directory")?;
        let damaged = run.report();
        for p in [&journal, &scratch] {
            assert!(
                damaged
                    .diagnostics
                    .iter()
                    .any(|s| s.contains(p.to_str().unwrap()))
            );
        }
        assert_eq!(damaged.candidates[0].token, report.candidates[0].token);
        let copy = run.extract(&dest, Some(&report.candidates[0].token))?;
        assert_eq!(fs::read(&path)?, b"changed");
        assert!(journal.is_dir());
        assert_eq!(fs::read(scratch)?, b"not a directory");
        drop(run);
        fs::rename(project.parent().unwrap(), dir.path().join("offline"))?;
        assert_eq!(project_io::load_project(&copy)?, state);
        Ok(())
    }
}
