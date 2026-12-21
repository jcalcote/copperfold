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
        for d in manifest.documents {
            let bytes = self.blob(commit, &d.path)?;
            let dest = dir.join(d.path);
            fs::create_dir_all(dest.parent().unwrap())?;
            fs::write(dest, bytes)?;
        }
        Ok(load_project(&dir.join(name))?)
    }
    fn read_revision(&self, id: &str, state: &ProjectState) -> Result<ProjectState> {
        let tmp = tempfile::tempdir()?;
        oid(id)?;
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
        revision: ProjectRevision,
    ) -> Result<String> {
        ensure!(!destination.exists(), "Choose a new release directory");
        let parent = destination.parent().context("Missing release parent")?;
        let temp = tempfile::tempdir_in(parent)?;
        let root = temp.path();
        let state = self.materialize(commit, &root.join("Source"))?;
        let mut findings = crate::checks::erc(&state);
        findings.extend(crate::checks::drc(&state));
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
        for name in files(&state, self.path)? {
            sources.insert(
                name.clone(),
                format!(
                    "{:x}",
                    Sha256::digest(fs::read(root.join("Source").join(name))?)
                ),
            );
        }
        let record = serde_json::json!({"commit":commit,"tag":tag,"project":state.manifest.name,"source_sha256":sources,"checks":findings,"outputs":manifest});
        fs::write(
            root.join("release.json"),
            serde_json::to_vec_pretty(&record)?,
        )?;
        ensure!(!destination.exists(), "Destination exists");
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
        if !matches!(action, Compare(_) | Fetch(_) | Init | MergePreview(_)) {
            ensure!(
                clean || matches!(action, Reload),
                "Save or discard editor changes first"
            );
            ensure!(
                s.stamp == stamp,
                "Git state changed. Refresh and review again"
            );
        }
        ensure!(
            !external || matches!(action, Reload | Resolve { .. } | Compare(_) | Fetch(_)),
            "Project changed on disk. Reload before continuing"
        );
        let mut reload = false;
        report.message = match action.clone() {
            Status => unreachable!(),
            Init => {
                self.init()?;
                "Git ready · review files and commit".into()
            }
            Commit(msg) => self.commit(state, &s, &msg)?,
            Reload => {
                reload = true;
                if clean {
                    "Reloaded saved project".into()
                } else {
                    let dir = self
                        .dir
                        .join(".eda/recovery")
                        .join(eda_model::Id::new_v4().to_string());
                    let copy = dir.join(self.path.file_name().context("Missing project name")?);
                    eda_format::project_io::save_all(&copy, state)?;
                    load_project(&copy)?;
                    format!(
                        "Reloaded disk files. Previous editor contents saved in {}",
                        copy.display()
                    )
                }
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
                        target.manifest.documents == state.manifest.documents,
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
                    );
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
                let prefix = self.prefix()?;
                let (mut allowed, _) = self.managed(state)?;
                allowed.extend(files(&self.read_revision(&id, state)?, self.path)?);
                for p in self
                    .git(&["diff", "--name-only", "--no-renames", "-z", "HEAD", &id])?
                    .split_terminator('\0')
                {
                    ensure!(
                        p.strip_prefix(&prefix)
                            .is_some_and(|name| allowed.contains(name)
                                || (!name.contains('/') && name.ends_with(".edasim"))),
                        "Checkout also changes {p}. Close affected projects and switch with Git."
                    );
                }
                if pull {
                    self.git(&["merge", "--no-overwrite-ignore", "--ff-only", &id])?;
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
                self.git(&[
                    "push",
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
                self.release(&id, &tag, &destination, engine.revision())?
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
                fs::create_dir_all(&backup)?;
                fs::copy(&file, backup.join(file.file_name().unwrap()))?;
                self.git(&[
                    "checkout",
                    if theirs { "--theirs" } else { "--ours" },
                    "--",
                    &path,
                ])?;
                self.git(&["add", "--", &path])?;
                format!(
                    "Staged {path}. Finish the merge in Git and reload. Backup in {}",
                    backup.display()
                )
            }
        };
        if reload {
            let next = load_project(self.path)?;
            ensure!(
                next.manifest.id == engine.snapshot().manifest.id,
                "Project identity changed. Reopen this project."
            );
            engine.reload_checkout(next);
            report.reloaded = true;
        }
        report.status = self.status(engine.snapshot())?;
        report.status.changed_on_disk = external && !reload;
        Ok(report)
    }
}
