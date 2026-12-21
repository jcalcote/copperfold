//! Local History reviews bind each event to its physical artifacts. AutoSave
//! native paths are rotating slots, never part of an event's deletion set.
use super::*;
use same_file::Handle;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct Artifact {
    path: PathBuf,
    hash: String,
    file: Arc<Handle>,
    parent: Arc<Handle>,
}
impl Artifact {
    pub fn read(path: &Path) -> Result<(Self, Vec<u8>)> {
        safe(path)?;
        ensure!(path.is_file(), "Missing {}", path.display());
        let file = Handle::from_path(path)?;
        let parent = Handle::from_path(path.parent().context("No parent")?)?;
        let bytes = fs::read(path)?;
        Ok((
            Self {
                path: path.into(),
                file: file.into(),
                parent: parent.into(),
                hash: digest(&bytes),
            },
            bytes,
        ))
    }
    pub fn check(&self) -> Result<Vec<u8>> {
        let (actual, bytes) = Self::read(&self.path)?;
        ensure!(
            actual == *self,
            "Changed {}. Refresh history",
            self.path.display()
        );
        Ok(bytes)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub sequence: Option<u64>,
    pub revision: u64,
    pub time: u64,
    pub label: Option<String>,
    pub auto: bool,
    pub native: Option<PathBuf>,
    pub content: String,
    artifacts: Vec<Artifact>,
    zip: Option<Vec<u8>>,
}
impl Event {
    pub fn artifacts(&self) -> &[Artifact] {
        &self.artifacts
    }
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.artifacts.iter().map(|a| a.path.as_path())
    }
    pub fn bytes(&self) -> Result<Vec<u8>> {
        let mut data = None;
        for a in &self.artifacts {
            let bytes = a.check()?;
            if Some(&a.path) == self.native.as_ref() {
                data = Some(bytes);
            } else if a.path.extension().is_some_and(|s| s == "Zip") {
                data = Some(verify(
                    &bytes,
                    &serde_json::from_slice(self.zip.as_ref().context("Missing ZIP index")?)?,
                )?);
            }
        }
        let data = data.context("Missing archive")?;
        ensure!(digest(&data) == self.content, "Archive content changed");
        Ok(data)
    }
    pub fn name(&self) -> String {
        format!(
            "{}{} · r{} {}",
            if self.auto { "AutoSave " } else { "" },
            self.sequence
                .map_or_else(|| format!("Native {}", self.time), |n| format!("#{n}")),
            self.revision,
            self.label.as_deref().unwrap_or("")
        )
    }
}
pub(super) fn provenance(path: &Path) -> Result<Option<String>> {
    let file = path.with_extension("origin");
    safe(&file)?;
    Ok(if file.try_exists()? {
        let origin = fs::read_to_string(file)?;
        ensure!(
            origin.starts_with("Revert to ") && origin.len() <= 4096,
            "Unrecognized history provenance"
        );
        Some(origin)
    } else {
        None
    })
}

#[derive(Clone, Debug)]
pub struct Review {
    pub source: Source,
    dir: PathBuf,
    index: PathBuf,
    current: Artifact,
    pub events: Vec<Event>,
    pub warnings: Vec<String>,
}
fn read_index(path: &Path) -> Result<Index> {
    safe(path)?;
    Ok(if path.try_exists()? {
        serde_json::from_slice(&fs::read(path)?)?
    } else {
        Index::default()
    })
}

/// Recover the revision from the document, never from an index or filename.
pub fn checked_revision(path: &Path, id: Id, bytes: &[u8]) -> Result<u64> {
    use crate::model_codec as codec;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .context("Missing document extension")?
        .to_ascii_lowercase();
    let (actual, rev) = match ext.as_str() {
        "edabom" => {
            let d = crate::project_io::parse_bom(bytes)?;
            (d.id, d.revision)
        }
        "edadwf" => {
            let d: eda_model::project::DrawingFile = serde_json::from_slice(bytes)?;
            ensure!(
                d.content
                    .get("id")
                    .and_then(|x| x.as_str())
                    .and_then(|s| s.parse::<Id>().ok())
                    == Some(id),
                "Mismatched drawing content"
            );
            (d.id, d.revision)
        }
        "edaoutjob" => {
            let d = crate::manifest::parse_output_job(std::str::from_utf8(bytes)?)?;
            d.check_layout().map_err(anyhow::Error::msg)?;
            (d.id, d.revision)
        }
        _ => {
            let d = crate::cfb::read_bytes(bytes)?;
            match ext.as_str() {
                "edasch" => {
                    codec::decode_schematic(&d)?;
                }
                "edapcb" => {
                    codec::decode_pcb(&d)?;
                }
                "edaschlib" => {
                    codec::decode_symbols(&d)?;
                }
                "edapcblib" => {
                    codec::decode_footprints(&d)?;
                }
                _ => anyhow::bail!("Unrecognized history document"),
            }
            (d.id, d.revision)
        }
    };
    ensure!(
        actual == id && rev < u64::MAX,
        "Incompatible archive identity or revision"
    );
    Ok(rev)
}
pub fn native_revision(
    path: &Path,
    id: Id,
    native: &Path,
    bytes: &[u8],
    free: bool,
) -> Result<(u64, u64)> {
    let revision = checked_revision(path, id, bytes)?;
    let (time, tail) = native
        .file_stem()
        .and_then(|n| n.to_str())
        .and_then(|s| s.split_once('-'))
        .context("Invalid archive name")?;
    if !free || Id::parse_str(tail).is_err() {
        ensure!(
            tail == format!("{revision}-{}", &digest(bytes)[..12]),
            "Archive name disagrees with actual revision or digest · {}",
            native.display()
        );
    }
    Ok((time.parse()?, revision))
}
impl Review {
    pub fn read(source: Source, manifest: Option<&eda_model::Manifest>) -> Result<Self> {
        let review = Self::browse(source, manifest)?;
        ensure!(review.warnings.is_empty(), "{}", review.warnings.join("\n"));
        Ok(review)
    }
    pub fn browse(source: Source, manifest: Option<&eda_model::Manifest>) -> Result<Self> {
        let dir = match (&source.project, manifest) {
            (Some(project), Some(m)) => crate::history::member_dir(
                project.parent().context("No owner folder")?,
                m,
                source.id,
            )?,
            (None, None) => source
                .path
                .with_file_name(".eda/free-history")
                .join(digest(source.path.as_os_str().as_encoded_bytes()))
                .join(source.id.to_string()),
            _ => anyhow::bail!("Wrong history owner"),
        };
        let index = profile()?
            .join("HistoryIndex")
            .join(source.key())
            .join("versions.json");
        let (current, bytes) = Artifact::read(&source.path)?;
        ensure!(
            checked_revision(&source.path, source.id, &bytes)? == source.revision,
            "Current file revision changed"
        );
        let mut review = Self {
            source,
            dir,
            index,
            current,
            events: vec![],
            warnings: vec![],
        };
        let index = match read_index(&review.index) {
            Ok(i) => i,
            Err(e) => {
                review
                    .warnings
                    .push(format!("{} · {e:#}", review.index.display()));
                Index::default()
            }
        };
        let mut warnings = vec![];
        match review.collect(&index, &mut warnings) {
            Ok(events) => review.events = events,
            Err(e) => {
                warnings.push(format!("{} · {e:#}", review.index.display()));
                review.events = review.collect(&Index::default(), &mut warnings)?;
            }
        }
        review.warnings.extend(warnings);
        Ok(review)
    }
    fn collect(&self, index: &Index, warnings: &mut Vec<String>) -> Result<Vec<Event>> {
        safe(&self.dir)?;
        let mut result = Vec::new();
        let mut numbers = std::collections::HashSet::new();
        let mut keys = std::collections::HashSet::new();
        for v in index.versions.iter().chain(&index.retired) {
            ensure!(
                numbers.insert(v.sequence) && (v.auto || keys.insert(v.native.file_name())),
                "Ambiguous history entries"
            );
        }
        let mut natives = crate::history::retained_in(&self.dir)?;
        for v in index.versions.iter().chain(index.retired.iter()) {
            let mut artifacts = vec![];
            let mut native = None;
            if !v.auto {
                if let Some(i) = natives
                    .iter()
                    .position(|p| p.file_name() == v.native.file_name())
                {
                    let path = natives[i].clone();
                    let checked = (|| -> Result<_> {
                        let (a, data) = Artifact::read(&path)?;
                        ensure!(
                            native_revision(
                                &self.source.path,
                                self.source.id,
                                &path,
                                &data,
                                self.source.project.is_none()
                            )?
                            .1 == v.revision,
                            "Index revision mismatch"
                        );
                        ensure!(
                            a.hash == v.content,
                            "Changed native backup {}",
                            v.native.display()
                        );
                        let mut artifacts = vec![a];
                        if provenance(&path)?.is_some() {
                            artifacts.push(Artifact::read(&path.with_extension("origin"))?.0);
                        }
                        Ok(artifacts)
                    })();
                    match checked {
                        Ok(items) => {
                            native = Some(natives.swap_remove(i));
                            artifacts = items
                        }
                        Err(e) => warnings.push(format!("{} · {e:#}", path.display())),
                    }
                } else if index.retired.iter().any(|r| r.sequence == v.sequence) {
                    continue;
                }
            }
            let mut zip = None;
            if !index.retired.iter().any(|r| r.sequence == v.sequence)
                && (v.archive.is_symlink() || v.archive.try_exists().unwrap_or(true))
            {
                let checked = (|| -> Result<_> {
                    let (a, bytes) = Artifact::read(&v.archive)?;
                    let data = verify(&bytes, v)?;
                    ensure!(
                        checked_revision(&self.source.path, self.source.id, &data)? == v.revision,
                        "ZIP revision mismatch"
                    );
                    Ok((a, serde_json::to_vec(v)?))
                })();
                match checked {
                    Ok((a, b)) => {
                        artifacts.push(a);
                        zip = Some(b)
                    }
                    Err(e) => warnings.push(format!("{} · {e:#}", v.archive.display())),
                }
            }
            if !artifacts.is_empty() {
                result.push(Event {
                    sequence: Some(v.sequence),
                    revision: v.revision,
                    time: v.time,
                    label: v.label.clone(),
                    auto: v.auto,
                    native,
                    content: v.content.clone(),
                    artifacts,
                    zip,
                });
            }
        }
        for path in natives {
            let checked = (|| -> Result<()> {
                let (a, bytes) = Artifact::read(&path)?;
                let (time, revision) = native_revision(
                    &self.source.path,
                    self.source.id,
                    &path,
                    &bytes,
                    self.source.project.is_none(),
                )?;
                let label = index.labels.get(&path).cloned().or(provenance(&path)?);
                let content = a.hash.clone();
                let mut artifacts = vec![a];
                if provenance(&path)?.is_some() {
                    artifacts.push(Artifact::read(&path.with_extension("origin"))?.0);
                }
                result.push(Event {
                    sequence: None,
                    revision,
                    time,
                    label,
                    auto: false,
                    native: Some(path.clone()),
                    content,
                    artifacts,
                    zip: None,
                });
                Ok(())
            })();
            if let Err(e) = checked {
                warnings.push(format!("{} · {e:#}", path.display()));
            }
        }
        result.sort_by_key(|e| std::cmp::Reverse((e.time, e.sequence)));
        Ok(result)
    }
    pub fn check(&self) -> Result<()> {
        ensure!(
            self.warnings.is_empty(),
            "Repair invalid history before making changes"
        );
        self.current.check()?;
        let mut warnings = vec![];
        ensure!(
            self.events == self.collect(&read_index(&self.index)?, &mut warnings)?
                && warnings.is_empty(),
            "History changed. Refresh and select again"
        );
        Ok(())
    }
    /// Legacy directories live beside the member, so a manifest in *any*
    /// ancestor of that file may bind the same private history.
    pub fn exclusive(&self) -> Result<()> {
        for root in self.source.path.ancestors().skip(1) {
            for marker in [
                "save-all.intent",
                "rename.intent",
                "group-rename.intent",
                "membership",
            ] {
                let path = root.join(".eda").join(marker);
                safe(&path)?;
                ensure!(
                    !path.try_exists()?,
                    "Resolve interrupted operation first · {}",
                    path.display()
                );
            }
            for file in fs::read_dir(root)? {
                let path = file?.path();
                if !path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("edaproj"))
                {
                    continue;
                }
                safe(&path)?;
                let manifest = crate::manifest::parse_project(&fs::read_to_string(&path)?)?;
                if !manifest.documents.iter().any(|d| d.id == self.source.id) {
                    continue;
                }
                let dir = crate::history::member_dir(root, &manifest, self.source.id)?;
                if Some(&path) == self.source.project.as_ref() {
                    ensure!(dir == self.dir, "History binding changed");
                } else {
                    ensure!(
                        dir != self.dir
                            && !(dir.exists()
                                && self.dir.exists()
                                && same_file::is_same_file(&dir, &self.dir)?),
                        "History shared by {}",
                        path.display()
                    );
                }
            }
        }
        Ok(())
    }
    pub fn apply(&self, indices: &[usize], label: Option<&str>, protected: bool) -> Result<()> {
        ensure!(!indices.is_empty(), "Select history first");
        ensure!(
            !self.source.path.metadata()?.permissions().readonly(),
            "Read-only document"
        );
        let dir = self.index.parent().unwrap();
        folder(dir)?;
        let lock = dir.join("lock");
        safe(&lock)?;
        let lock = fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(lock)?;
        lock.try_lock()?;
        self.check()?;
        let mut index = read_index(&self.index)?;
        ensure!(
            !index.versions.iter().any(|v| v.pending),
            "Retry pending history first"
        );
        self.exclusive()?;
        if let Some(l) = label {
            ensure!(
                indices.len() == 1
                    && !l.trim().is_empty()
                    && l.chars().count() <= 64
                    && !l.chars().any(char::is_control),
                "Use 1–64 printable characters"
            );
            ensure!(
                !self
                    .events
                    .iter()
                    .any(|e| e.label.as_ref().is_some_and(|x| x.eq_ignore_ascii_case(l))),
                "Label already in use"
            );
        }
        if self.dir.try_exists()? {
            for entry in fs::read_dir(&self.dir)? {
                let path = entry?.path();
                ensure!(
                    path.extension().is_some_and(
                        |x| x == "bak" || x == "origin" && path.with_extension("bak").is_file()
                    ),
                    "Pending retry or unknown private file · {}",
                    path.display()
                );
            }
        }
        let mut seen = std::collections::HashSet::new();
        for &i in indices {
            let e = self.events.get(i).context("Stale choice")?;
            ensure!(
                seen.insert(i) && (protected || e.label.is_none() || label.is_some()),
                "Confirm protected versions"
            );
            if let Some(path) = &e.native {
                ensure!(
                    !path.with_extension("retry").try_exists()?,
                    "Retry pending history first"
                );
            }
            if let Some(n) = e.sequence {
                let v = index
                    .versions
                    .iter()
                    .chain(&index.retired)
                    .find(|v| v.sequence == n)
                    .context("Missing entry")?;
                ensure!(
                    v.auto || e.native.as_ref() == Some(&v.native) || label.is_some(),
                    "Earlier binding retains this version. Review both native locations before removal."
                );
                if e.zip.is_some() {
                    let source = Source {
                        path: v.name.clone().into(),
                        ..self.source.clone()
                    };
                    let name = source.numbered(n)?;
                    let prefix = if v.auto {
                        format!("AutoSave-{}-", v.time)
                    } else {
                        String::new()
                    };
                    ensure!(
                        v.archive.file_name().and_then(|x| x.to_str())
                            == Some(&format!("{prefix}{name}.Zip")),
                        "Unsafe ZIP path"
                    );
                }
            }
            for a in &e.artifacts {
                ensure!(
                    self.events
                        .iter()
                        .flat_map(|r| &r.artifacts)
                        .filter(|b| b.file == a.file)
                        .count()
                        == 1,
                    "Ambiguous archive"
                );
                let m = a.path.metadata()?;
                ensure!(!m.permissions().readonly(), "Read-only history");
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    ensure!(m.nlink() == 1, "Linked archive");
                }
            }
        }
        for (done, &i) in indices.iter().enumerate() {
            let e = &self.events[i];
            if label.is_none() {
                for a in e.artifacts.iter().rev() {
                    self.current.check()?;
                    self.exclusive()?;
                    a.check()?;
                    fs::remove_file(&a.path).with_context(|| {
                        format!(
                            "{done} complete. Check remaining artifacts at {}",
                            a.path.display()
                        )
                    })?;
                    sync_parent(&a.path)?;
                }
            }
            if let Some(sequence) = e.sequence {
                for entries in [&mut index.versions, &mut index.retired] {
                    if let Some(pos) = entries.iter().position(|v| v.sequence == sequence) {
                        if let Some(l) = label {
                            entries[pos].label = Some(l.into());
                        } else {
                            entries.remove(pos);
                        }
                    }
                }
            } else if let Some(p) = &e.native {
                if let Some(l) = label {
                    index.labels.insert(p.clone(), l.into());
                } else {
                    index.labels.remove(p);
                }
            }
            publish_bytes(&self.index, &serde_json::to_vec_pretty(&index)?)?;
        }
        Ok(())
    }
    /// Folder relinking moves only validated private archives. Public ZIPs
    /// keep their historical locations. Carry labels and retry-free native
    /// pointers before retiring the previous paths under the rename intent.
    pub fn private_paths(&self) -> impl Iterator<Item = &Path> {
        self.events
            .iter()
            .flat_map(|e| e.paths())
            .filter(|p| p.parent() == Some(&self.dir))
    }
    pub fn relink(&self, old: &Path, new: &Path) -> Result<()> {
        let Some(parent) = self.index.parent() else {
            anyhow::bail!("Missing index directory")
        };
        folder(parent)?;
        let lock = parent.join("lock");
        safe(&lock)?;
        let file = fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(lock)?;
        file.try_lock()?;
        self.check()?;
        let mut index = read_index(&self.index)?;
        ensure!(
            !index.versions.iter().any(|v| v.pending),
            "Retry pending copies before moving history"
        );
        for source in self.private_paths() {
            let target = new.join(source.strip_prefix(old)?);
            safe(&target)?;
            ensure!(
                fs::read(&target)? == fs::read(source)?,
                "Invalid relocated archive"
            );
            if let Some(label) = index.labels.remove(source) {
                index.labels.insert(target.clone(), label);
            }
            for v in index.versions.iter_mut().chain(&mut index.retired) {
                if !v.auto && v.native == source {
                    v.native = target.clone();
                }
            }
        }
        self.check()?;
        publish_bytes(&self.index, &serde_json::to_vec_pretty(&index)?)?;
        Ok(())
    }
    pub fn revert(&self, i: usize, check: impl Fn() -> Result<()>) -> Result<()> {
        let event = self.events.get(i).context("Stale choice")?;
        self.check()?;
        self.exclusive()?;
        let bytes = event.bytes()?;
        let path = &self.source.path;
        ensure!(
            !path.metadata()?.permissions().readonly(),
            "Read-only document"
        );
        let old = self.current.check()?;
        folder(&self.dir)?;
        let archive = self.dir.join(format!(
            "{}-{}-{}.bak",
            now()?,
            self.source.revision,
            &self.current.hash[..12]
        ));
        let write = |p: &Path, data: &[u8]| -> Result<()> {
            let mut file = fs::File::create_new(p)?;
            file.write_all(data)?;
            file.sync_all()?;
            sync_parent(p)?;
            ensure!(fs::read(p)? == data, "Staging failed");
            Ok(())
        };
        let temp = path.with_file_name(format!("{}.tmp", Id::new_v4()));
        write(&temp, &bytes)?;
        let staged = Artifact::read(&temp)?.0;
        let result = (|| -> Result<()> {
            check()?;
            self.check()?;
            write(&archive, &old)?;
            let origin = archive.with_extension("origin");
            let label = format!(
                "Revert to {} · {}",
                event.name().chars().take(160).collect::<String>(),
                event.time
            );
            write(&origin, label.as_bytes())?;
            check()?;
            self.current.check()?;
            self.exclusive()?;
            event.bytes()?;
            staged.check()?;
            ensure!(
                fs::read(&archive)? == old && fs::read(&origin)? == label.as_bytes(),
                "Predecessor changed"
            );
            fs::rename(&temp, path)?;
            if let Err(e) = sync_parent(path) {
                warn(format!("Reverted. Check durability · {e}"));
            }
            Ticket::queue(self.source.clone(), archive, &old).finish();
            Ok(())
        })();
        if result.is_err() && staged.check().is_ok() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}

/// Enumerate even when the current file cannot be opened. A broken index
/// cannot authorize mutation, but local ZIPs and native rows stand alone.
pub fn offline(
    source: &Source,
    manifest: &eda_model::Manifest,
    issues: &mut Vec<String>,
) -> Vec<PathBuf> {
    let mut paths = std::collections::BTreeSet::new();
    let Some(owner) = source.project.as_ref() else {
        return vec![];
    };
    let Some(root) = owner.parent() else {
        return vec![];
    };
    let indexed = || -> Result<Vec<PathBuf>> {
        let file = profile()?
            .join("HistoryIndex")
            .join(source.key())
            .join("versions.json");
        let index = read_index(&file).with_context(|| file.display().to_string())?;
        Ok(index
            .versions
            .into_iter()
            .filter(|v| !v.pending)
            .map(|v| v.archive)
            .collect())
    };
    match indexed() {
        Ok(p) => paths.extend(p),
        Err(e) => issues.push(format!("{e:#}")),
    }
    let native = || -> Result<_> {
        let dir = crate::history::member_dir(root, manifest, source.id)?;
        safe(&dir)?;
        Ok(crate::history::retained_in(&dir)?)
    };
    match native() {
        Ok(p) => paths.extend(p),
        Err(e) => issues.push(format!("{e:#}")),
    }
    let mut dirs = vec![
        root.join("History")
            .join(source.path.parent().unwrap().strip_prefix(root).unwrap()),
    ];
    match Policy::load().and_then(|p| source.destination(&p)) {
        Ok(dir) if !dirs.contains(&dir) => dirs.push(dir),
        Err(e) => issues.push(format!("{e:#}")),
        _ => {}
    }
    for dir in dirs {
        let mut scan = || -> Result<()> {
            safe(&dir)?;
            if dir.try_exists()? {
                let (stem, ext) = source
                    .leaf()?
                    .rsplit_once('.')
                    .context("Missing file type")?;
                for e in fs::read_dir(&dir)? {
                    let path = e?.path();
                    let name = path.file_name().unwrap().to_string_lossy();
                    if name.contains(&format!("{stem}.~("))
                        && name
                            .to_lowercase()
                            .ends_with(&format!(").{ext}.zip").to_lowercase())
                    {
                        paths.insert(path);
                    }
                }
            }
            Ok(())
        };
        if let Err(e) = scan() {
            issues.push(format!("{} · {e:#}", dir.display()));
        }
    }
    paths.into_iter().collect()
}
pub fn offline_bytes(source: &Source, path: &Path, bytes: &[u8]) -> Result<Vec<u8>> {
    if path.extension().is_some_and(|s| s == "bak") {
        native_revision(&source.path, source.id, path, bytes, false)?;
        return Ok(bytes.to_vec());
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    ensure!(archive.len() == 1, "Expected one archived document");
    let mut file = archive.by_index(0)?;
    let size = file.size();
    ensure!(
        file.is_file()
            && !file.is_symlink()
            && file.name_raw() == source.leaf()?.as_bytes()
            && size <= 256 * 1024 * 1024,
        "Unexpected ZIP member"
    );
    let mut unpacked = vec![];
    (&mut file).take(size + 1).read_to_end(&mut unpacked)?;
    ensure!(unpacked.len() as u64 == size, "Wrong ZIP size");
    Ok(unpacked)
}
