use super::*;
use crate::{Engine, undo::Origin};
use eda_format::project_io::load_project;
use eda_model::Severity;
fn oid(s: &str) -> Result<()> {
    ensure!(
        matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit()),
        "Select a commit"
    );
    Ok(())
}
impl Repo<'_> {
    pub(super) fn blob(&self, commit: &str, name: &str) -> Result<Vec<u8>> {
        safe(name)?;
        let entry = self.git(&["ls-tree", "-z", commit, "--", name])?;
        ensure!(
            entry.starts_with("100644 blob ") || entry.starts_with("100755 blob "),
            "Missing or linked file {name} in revision"
        );
        let id = entry.split_whitespace().nth(2).context("Missing blob")?;
        self.raw(&["cat-file", "blob", id])
    }
    fn materialize(&self, commit: &str, dir: &Path) -> Result<ProjectState> {
        oid(commit)?;
        let name = self
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .context("Missing project name")?;
        self.load_tree(commit, dir, name)
    }
    fn load_tree(&self, commit: &str, dir: &Path, name: &str) -> Result<ProjectState> {
        let bytes = self.blob(commit, name)?;
        let manifest = eda_format::manifest::parse_project(std::str::from_utf8(&bytes)?)?;
        fs::create_dir_all(dir)?;
        fs::write(dir.join(name), bytes)?;
        for file in manifest
            .documents
            .iter()
            .map(|d| &d.path)
            .chain(manifest.attachments.values())
        {
            let bytes = self.blob(commit, file)?;
            let dest = dir.join(file);
            fs::create_dir_all(dest.parent().unwrap())?;
            fs::write(dest, bytes)?;
        }
        Ok(load_project(&dir.join(name))?)
    }
    /// Only resolve paths declared by this project's historical manifest.
    pub fn review_member(
        &self,
        commit: &str,
        state: &ProjectState,
        id: eda_model::Id,
    ) -> Result<(String, Vec<u8>, ProjectState)> {
        let snapshot = self.read_revision(commit, state)?;
        let mut docs = snapshot.manifest.documents.iter().filter(|d| d.id == id);
        let path = docs
            .next()
            .context("Document absent from this revision")?
            .path
            .clone();
        ensure!(docs.next().is_none(), "Ambiguous document identity");
        Ok((
            format!("{}{path}", self.prefix()?),
            self.blob(commit, &path)?,
            snapshot,
        ))
    }

    pub fn conflict_inputs(&self, path: &str) -> Result<[Vec<u8>; 2]> {
        safe(path)?;
        let stage = |n| self.raw(&["cat-file", "blob", &format!(":{n}:./{path}")]);
        Ok([stage(2)?, stage(3)?])
    }

    fn read_revision(&self, id: &str, state: &ProjectState) -> Result<ProjectState> {
        let tmp = tempfile::tempdir()?;
        oid(id)?;
        ensure!(
            self.git(&["cat-file", "-t", id])? == "commit",
            "Select a commit"
        );
        let (name, _) = self
            .manifest_at(id, state)?
            .context("Cannot find this project in the selected revision")?;
        let target = self.load_tree(id, tmp.path(), &name)?;
        ensure!(
            target.manifest.id == state.manifest.id,
            "Revision belongs to another project"
        );
        Ok(target)
    }
    fn clean_tree(&self) -> Result<()> {
        ensure!(
            self.git(&["status", "--porcelain", "--untracked-files=normal"])?
                .is_empty(),
            "Commit or move outstanding repository changes first"
        );
        Ok(())
    }
    fn checked_ref(&self, kind: &str, name: &str) -> Result<String> {
        ensure!(
            !name.starts_with('-') && !name.trim().is_empty(),
            "Enter a valid {kind} name"
        );
        let full = format!("refs/{kind}/{name}");
        self.git(&["check-ref-format", &full])?;
        Ok(full)
    }
    fn release(
        &self,
        commit: &str,
        tag: &str,
        destination: &Path,
        engine: &Engine,
        stamp: &str,
    ) -> Result<String> {
        let revision = engine.revision();
        ensure!(!destination.exists(), "Choose a new release directory");
        let parent = destination.parent().context("Missing release parent")?;
        let temp = tempfile::tempdir_in(parent)?;
        let root = temp.path();
        let state = self.materialize(commit, &root.join("Source"))?;
        ensure!(
            crate::release::matches_saved(&state, engine.saved_snapshot()),
            "Tagged project differs from the editor. Review and reopen."
        );
        let mut findings = crate::checks::erc(&state);
        let batch = crate::checks::batch::run(&state);
        ensure!(
            !batch.incomplete,
            "Release blocked · incomplete DRC · {}",
            batch.notes.join(" · ")
        );
        findings.extend(batch.findings);
        let errors = findings
            .iter()
            .filter(|f| f.severity != Severity::Warning)
            .count();
        let pending = crate::eco::propose(&state, revision).pending_count()?;
        ensure!(
            errors == 0 && pending == 0,
            "Release blocked · {errors} ERC/DRC errors, {pending} pending ECO rows"
        );
        use eda_model::project::AssemblyOutput::{BillOfMaterials, PickPlace};
        let job = &state.output_job;
        ensure!(
            job.drill_enabled
                && state
                    .pcb
                    .board
                    .layers()
                    .iter()
                    .all(|l| job.gerber_layers.contains(&l.gerber()))
                && job.assembly_enabled(BillOfMaterials)
                && job.assembly_enabled(PickPlace)
                && ["top_copper", "bottom_copper", "board_outline"]
                    .iter()
                    .all(|key| job.gerber_layers.iter().any(|name| name == key)),
            "Enable top and bottom copper, every inner foil, board outline, drill, BOM and pick and place in the Output Job, then commit and tag"
        );
        if let Some(l) = &job.layout {
            use eda_model::outputs::Generator as G;
            let f = l.active.folder().context("Missing output folder")?;
            ensure!(
                [G::Gerber, G::Drill, G::Drc, G::Bom, G::PickPlace]
                    .iter()
                    .all(|g| f.links.contains(g))
                    && state
                        .pcb
                        .board
                        .layers()
                        .iter()
                        .all(|layer| job.gerber_layers.contains(&layer.gerber())),
                "Link all physical copper, outline, drill, DRC, BOM and placement in the selected folder"
            );
        }
        let mut selected = None;
        for g in crate::outputs::profile(&state)
            .folder()
            .unwrap()
            .links
            .iter()
            .copied()
            .filter(|g| g.population())
        {
            if g == eda_model::outputs::Generator::Gerber
                && !job.gerber_layers.iter().any(|l| l.ends_with("_paste"))
            {
                continue;
            }
            let v = job.population(g);
            ensure!(
                *selected.get_or_insert(v) == v,
                "Select a single assembly population for tagged release"
            );
        }
        let manifest = crate::export::generate(&state, revision, &root.join("Outputs"))?;
        ensure!(
            job.layout.is_none() || manifest.validation_status == "passed",
            "Selected folder must pass DRC"
        );
        let mut sources = BTreeMap::new();
        for name in files(&state, self.path)?
            .into_iter()
            .chain(state.manifest.attachments.values().cloned())
        {
            let live = self.dir.join(&name);
            crate::commands::attachments::ordinary(&live)?;
            let bytes = fs::read(root.join("Source").join(&name))?;
            ensure!(
                fs::read(live)? == bytes,
                "Working source differs from tag: {name}. Commit or restore it before release."
            );
            sources.insert(name, format!("{:x}", Sha256::digest(bytes)));
        }
        let record = serde_json::json!({"commit":commit,"tag":tag,"project":state.manifest.name,"source_sha256":sources,"checks":findings,"outputs":manifest});
        fs::write(
            root.join("release.json"),
            serde_json::to_vec_pretty(&record)?,
        )?;
        ensure!(
            self.status(engine.snapshot())?.stamp == stamp,
            "Git state changed while generating. Review the tag again."
        );
        // A release may be built directly inside this worktree. Only our
        // private staging directory may appear as an untracked change.
        let repo = PathBuf::from(self.git(&["rev-parse", "--show-toplevel"])?).canonicalize()?;
        let staging = root.canonicalize()?;
        for entry in self
            .git(&["status", "--porcelain=v1", "-z", "--untracked-files=all"])?
            .split_terminator('\0')
        {
            ensure!(
                entry.starts_with("?? ") && repo.join(&entry[3..]).starts_with(&staging),
                "Repository changed during release"
            );
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        rustix::fs::renameat_with(
            rustix::fs::CWD,
            root,
            rustix::fs::CWD,
            destination,
            rustix::fs::RenameFlags::NOREPLACE,
        )?;
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        fs::rename(root, destination)?;
        Ok(format!(
            "Released {tag} from {commit} to {}",
            destination.display()
        ))
    }
    fn remote(&self, name: &str, status: &Status) -> Result<()> {
        ensure!(
            !name.starts_with('-') && status.remotes.iter().any(|s| s == name),
            "Select a configured Git remote"
        );
        Ok(())
    }
    // A normal fetch can leave a deleted or excluded remote branch in
    // refs/remotes. Do not prune the user's refs or accept that stale tip.
    fn live_tip(&self, remote: &str, branch: &str, id: &str) -> Result<bool> {
        let target = self.checked_ref("heads", branch)?;
        let refs = self.git(&["ls-remote", "--refs", "--", remote, &target])?;
        Ok(refs
            .lines()
            .any(|line| line.split_once('\t') == Some((id, target.as_str()))))
    }

    // Include newly referenced files as well as the editor attachments needed
    // for a dirty backup. A changed manifest alone cannot certify its children.
    fn reload_stamp(&self, state: &ProjectState) -> Result<String> {
        crate::commands::attachments::ordinary(self.path)?;
        let manifest = eda_format::manifest::parse_project(&fs::read_to_string(self.path)?)?;
        ensure!(
            manifest.id == state.manifest.id,
            "Project identity changed. Reopen this project."
        );
        let mut names = BTreeSet::from([self
            .path
            .file_name()
            .and_then(|s| s.to_str())
            .context("Missing project name")?
            .to_owned()]);
        for name in manifest
            .documents
            .iter()
            .map(|d| &d.path)
            .chain(manifest.attachments.values())
            .chain(state.manifest.attachments.values())
        {
            safe(name)?;
            crate::commands::attachments::ordinary(&self.dir.join(name)).with_context(|| {
                format!("Missing or linked file · {name}. Repair it before reloading.")
            })?;
            names.insert(name.clone());
        }
        digest(self.dir, names)
    }

    pub fn reload_review(&self, engine: &Engine) -> ReloadReview {
        let mut review = ReloadReview {
            dirty: !engine.dirty_documents().is_empty(),
            history: engine.undo_tip().is_some() || engine.redo_tip().is_some(),
            ..Default::default()
        };
        match self.reload_stamp(engine.snapshot()) {
            Ok(stamp) => review.stamp = stamp,
            Err(e) => review.problem = Some(format!("{e:#}")),
        }
        review
    }

    pub fn prepare_reload(
        &self,
        engine: &Engine,
        review: &ReloadReview,
    ) -> Result<(ProjectState, String)> {
        let state = engine.snapshot();
        ensure!(
            engine.eco_warning().is_none(),
            "Apply or discard constraint drafts first"
        );
        ensure!(
            review.problem.is_none() && &self.reload_review(engine) == review,
            "Editor or disk changed. Refresh and review again."
        );
        ensure!(
            !self.dir.join(".eda/save-all.intent").try_exists()?,
            "Resolve interrupted save first"
        );
        let next = load_project(self.path).context("Cannot reload. Editor retained")?;
        ensure!(
            next.manifest.id == state.manifest.id,
            "Project identity changed"
        );
        let mut message = "Reloaded saved project".to_owned();
        if review.dirty {
            let base = self.dir.join(".eda/recovery");
            eda_format::recovery::folder(&base)?;
            let dir = base.join(eda_model::Id::new_v4().to_string());
            fs::create_dir(&dir)?;
            let copy = dir.join(self.path.file_name().context("Missing project name")?);
            for name in files(state, self.path)? {
                eda_format::recovery::folder(dir.join(name).parent().unwrap())?;
            }
            eda_format::project_io::save_all(&copy, state)?;
            for name in state.manifest.attachments.values() {
                safe(name)?;
                let source = self.dir.join(name);
                crate::commands::attachments::ordinary(&source)?;
                let dest = dir.join(name);
                eda_format::recovery::folder(dest.parent().unwrap())?;
                let mut output = fs::File::create_new(&dest)?;
                std::io::copy(&mut fs::File::open(&source)?, &mut output)?;
                output.sync_all()?;
                ensure!(
                    fs::read(&source)? == fs::read(&dest)?,
                    "Backup mismatch for {name}"
                );
            }
            ensure!(
                &load_project(&copy)? == state,
                "Recovery copy did not match the editor. Reload cancelled."
            );
            message = format!(
                "Reloaded disk files. Previous editor contents saved in {}",
                copy.display()
            );
        }
        ensure!(
            &self.reload_review(engine) == review && next == load_project(self.path)?,
            "Files changed during reload. Editor retained. Refresh and review again."
        );
        Ok((next, message))
    }

    pub fn run(
        &self,
        action: Action,
        engine: &mut Engine,
        stamp: &str,
        external: bool,
        origin: Origin,
    ) -> Result<Report> {
        use Action::*;
        let state = engine.snapshot();
        let mut report = Report::default();
        let mut s = self.status(state)?;
        if s.root.is_empty() {
            s.stamp = fingerprint(self.path, engine.saved_snapshot())?;
        }
        if matches!(action, Status) {
            report.status = s;
            report.status.changed_on_disk = external;
            return Ok(report);
        }
        let clean = engine.dirty_documents().is_empty();
        if !matches!(action, Compare(_) | Init) {
            ensure!(
                s.stamp == stamp,
                "Git state changed. Refresh and review again"
            );
        }
        if !matches!(action, Compare(_) | Fetch(_) | Init | MergePreview(_)) {
            ensure!(
                clean || matches!(action, Reload),
                "Save or discard editor changes first"
            );
        }
        ensure!(
            !external || matches!(action, Reload | Resolve { .. } | Compare(_) | Fetch(_)),
            "Project changed on disk. Reload before continuing"
        );
        if !matches!(action, Compare(_) | Status | Fetch(_) | Init) {
            ensure!(
                !self.dir.join(".eda/save-all.intent").try_exists()?,
                "Finish interrupted save before Git operations"
            );
        }
        let mut reload = false;
        let mut checkout = None;
        report.message = match action.clone() {
            Status => unreachable!(),
            Init => {
                self.init()?;
                "Git ready · review files and commit".into()
            }
            Commit(msg) => self.commit(state, &s, &msg)?,
            ReviewedReload { .. } => bail!("Use the owning desktop session for reviewed reload"),
            Reload => {
                let review = self.reload_review(engine);
                let (next, message) = self.prepare_reload(engine, &review)?;
                engine.reload_checkout(next);
                report.reloaded = true;
                report.message = message;
                report.status = self.status(engine.snapshot()).unwrap_or_default();
                return Ok(report);
            }
            Compare(id) | Restore(id) | MergePreview(id) | ApplyMerge(id) => {
                let mut target = self.read_revision(&id, state)?;
                let merge = matches!(action, MergePreview(_) | ApplyMerge(_));
                if merge {
                    self.clean_tree()?;
                    let base = self.git(&["merge-base", "HEAD", &id])?;
                    target = compare::merge(&self.read_revision(&base, state)?, state, &target)?;
                }
                let apply = matches!(action, Restore(_) | ApplyMerge(_));
                report.comparison = Some(if merge {
                    compare::diff(state, &target)?
                } else {
                    compare::diff(&target, state)?
                });
                if apply {
                    ensure!(
                        target.manifest.managed() == state.manifest.managed(),
                        "Constraint workflows differ. Open this revision in a separate checkout."
                    );
                    ensure!(
                        target.manifest.documents == state.manifest.documents
                            && target.manifest.attachments == state.manifest.attachments,
                        "Document list differs. Open this revision in a separate checkout."
                    );
                    ensure!(
                        s.files.is_empty(),
                        "Commit saved project changes before applying a revision"
                    );
                    engine.stage_revision(
                        target,
                        format!(
                            "{} {}",
                            if merge {
                                "Apply design changes"
                            } else {
                                "Restore revision"
                            },
                            &id[..10]
                        ),
                        origin,
                    )?;
                    report.reloaded = true;
                    "Applied in editor · review, Undo or Save All".into()
                } else {
                    format!(
                        "{} differences",
                        report.comparison.as_ref().unwrap().rows.len()
                    )
                }
            }
            Branch(name) => {
                self.checked_ref("heads", &name)?;
                ensure!(!s.head.is_empty(), "Commit the project first");
                self.clean_tree()?;
                self.git(&["switch", "-c", &name])?;
                format!("Created and switched to {name}")
            }
            Switch(name) | FastForward(name) => {
                self.clean_tree()?;
                let pull = matches!(action, FastForward(_));
                let target = if pull {
                    self.remote(&name, &s)?;
                    ensure!(!s.branch.is_empty(), "Switch to a local branch");
                    self.checked_ref("remotes", &format!("{name}/{}", s.branch))?
                } else {
                    ensure!(s.branches.contains(&name), "Select a local branch");
                    self.checked_ref("heads", &name)?
                };
                let id = self.git(&["rev-parse", "--verify", &target])?;
                if pull {
                    ensure!(
                        self.live_tip(&name, &s.branch, &id)?,
                        "Remote branch changed or disappeared. Fetch and review again."
                    );
                }
                let prefix = self.prefix()?;
                let (mut allowed, _) = self.managed(state)?;
                let next = self.materialize(&id, tempfile::tempdir()?.path())?;
                ensure!(
                    next.manifest.id == state.manifest.id,
                    "Target belongs to another project"
                );
                allowed.extend(files(&next, self.path)?);
                allowed.extend(next.manifest.attachments.values().cloned());
                checkout = Some(next);
                for p in self
                    .git(&["diff", "--name-only", "--no-renames", "-z", "HEAD", &id])?
                    .split_terminator('\0')
                {
                    ensure!(
                        p.strip_prefix(&prefix)
                            .is_some_and(|name| allowed.contains(name)
                                || (!name.contains('/')
                                    && eda_format::native::SIMULATION.accepts(name))),
                        "Checkout also changes {p}. Close affected projects and switch with Git."
                    );
                }
                ensure!(
                    self.status(state)?.stamp == stamp,
                    "Git state changed. Refresh and review again"
                );
                if pull {
                    self.git(&["merge-base", "--is-ancestor", &s.head, &id])
                        .context("Cannot fast-forward to this revision. Review branch history.")?;
                    self.git(&[
                        "merge",
                        "--no-overwrite-ignore",
                        "--no-squash",
                        "--ff-only",
                        &id,
                    ])?;
                    ensure!(
                        self.head() == id,
                        "Fast-forward did not reach the reviewed commit. Inspect the checkout and index."
                    );
                    self.clean_tree()?;
                } else {
                    self.git(&["switch", "--no-overwrite-ignore", "--no-guess", &name])?;
                }
                reload = true;
                format!("Updated to {}", &id[..10])
            }
            Tag(name) => {
                self.checked_ref("tags", &name)?;
                self.clean_tree()?;
                self.git(&["tag", &name, "HEAD"])?;
                format!("Tagged {name} locally")
            }
            Fetch(remote) => {
                self.remote(&remote, &s)?;
                self.git(&["fetch", "--", &remote])?;
                format!("Fetched {remote}")
            }
            Push(remote) => {
                self.remote(&remote, &s)?;
                ensure!(
                    !s.branch.is_empty() && !s.head.is_empty(),
                    "Select a branch with a commit"
                );
                ensure!(
                    s.push_targets.contains_key(&remote),
                    "Configure a single push destination"
                );
                ensure!(
                    self.git(&["config", "--bool", &format!("remote.{remote}.mirror")])
                        .as_deref()
                        .ok()
                        != Some("true"),
                    "Mirror pushes are unsupported"
                );
                self.git(&[
                    "push",
                    "--recurse-submodules=no",
                    "--no-follow-tags",
                    "--",
                    &remote,
                    &format!("{}:refs/heads/{}", s.head, s.branch),
                ])?;
                format!("Pushed {} to {remote}", s.branch)
            }
            Release { tag, destination } => {
                let r = self.checked_ref("tags", &tag)?;
                let id = self.git(&["rev-parse", "--verify", &format!("{r}^{{commit}}")])?;
                ensure!(id == s.head, "Select a tag on the current commit");
                self.clean_tree()?;
                self.release(&id, &tag, &destination, engine, stamp)?
            }
            Resolve { path, theirs } => {
                ensure!(
                    s.files.get(&path).is_some_and(|c| conflict(c)),
                    "No conflict for this path"
                );
                let file = self.dir.join(&path);
                ensure!(
                    file.is_file() && !file.is_symlink(),
                    "Resolve deleted or linked paths with external Git"
                );
                let backup = self
                    .dir
                    .join(".eda")
                    .join("conflicts")
                    .join(eda_model::Id::new_v4().to_string());
                use eda_format::recovery;
                use std::io::Write;
                recovery::safe(&file)?;
                let inputs = self.conflict_inputs(&path)?;
                let work = fs::read(&file)?;
                for (subdir, bytes) in [("", &work), ("ours", &inputs[0]), ("theirs", &inputs[1])] {
                    let folder = backup.join(subdir);
                    recovery::folder(&folder)?;
                    let copy = folder.join(file.file_name().unwrap());
                    let mut out = fs::File::create_new(&copy)?;
                    out.write_all(bytes)?;
                    out.sync_all()?;
                    ensure!(fs::read(copy)? == *bytes, "Cannot verify conflict backup");
                }
                let stage = if theirs { 3 } else { 2 };
                let chosen = self.git(&["rev-parse", "--verify", &format!(":{stage}:./{path}")])?;
                ensure!(
                    self.status(state)?.stamp == stamp && fs::read(&file)? == work,
                    "Conflict changed. Refresh and review again"
                );
                self.git(&[
                    "checkout",
                    if theirs { "--theirs" } else { "--ours" },
                    "--",
                    &path,
                ])?;
                ensure!(
                    fs::read(&file)? == inputs[usize::from(theirs)],
                    "Git checkout transformed file. Inspect backups in {}",
                    backup.display()
                );
                self.git(&["add", "--", &path])?;
                ensure!(
                    self.git(&["rev-parse", "--verify", &format!(":./{path}")])? == chosen
                        && fs::read(&file)? == inputs[usize::from(theirs)],
                    "Staged resolution differs from requested version. Inspect Git and backup at {}",
                    backup.display()
                );
                format!(
                    "Staged {path}. Finish the merge in Git and reload. Backup in {}",
                    backup.display()
                )
            }
        };
        if reload {
            let next = load_project(self.path)
                .with_context(|| format!("Cannot reload. Editor retained. {}", report.message))?;
            ensure!(
                checkout.is_none_or(|target| target == next),
                "Checkout differs from preview. Editor retained. Review disk changes."
            );
            for d in &next.manifest.documents {
                crate::commands::attachments::ordinary(&self.dir.join(&d.path))?;
            }
            ensure!(
                next.manifest.id == engine.snapshot().manifest.id,
                "Project identity changed. Reopen this project."
            );
            engine.reload_checkout(next);
            report.reloaded = true;
        }
        match self.status(engine.snapshot()) {
            Ok(status) => report.status = status,
            Err(error) if report.reloaded => report
                .message
                .push_str(&format!(" · Refresh Git status failed: {error:#}")),
            Err(error) => return Err(error).context(report.message),
        }
        if let Fetch(remote) = &action
            && let Some(id) = report.status.remote_heads.get(remote)
            && !self.live_tip(remote, &report.status.branch, id)?
        {
            report.status.remote_heads.remove(remote);
            report
                .message
                .push_str(" · Remote branch missing or changed. Review tracking refs.");
        }
        report.status.changed_on_disk = (external && !reload)
            || (matches!(action, Resolve { .. })
                && load_project(self.path).as_ref().ok() != Some(engine.saved_snapshot()));
        Ok(report)
    }
}
