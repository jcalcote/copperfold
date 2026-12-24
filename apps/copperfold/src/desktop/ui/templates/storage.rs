//! Local project templates are ordinary saved projects. Never infer ownership
//! of a directory from a manifest. Keep all mutations scoped to reviewed paths.
use super::*;
use eda_engine::{export::reject_links, release};
use eda_format::{manifest, project_io};
use eda_model::{DocumentKind, Id, ProjectState, parameters::Parameter};
use same_file::Handle;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    sync::Arc,
};

const MAX_FILES: usize = 4096;
const MAX_DEPTH: usize = 24;
const MAX_BYTES: u64 = 256 * 1024 * 1024;

fn ordinary(path: &Path) -> Result<fs::Metadata> {
    reject_links(path.parent().context("Missing folder")?)?;
    let m = path
        .symlink_metadata()
        .with_context(|| format!("Missing {}", path.display()))?;
    ensure!(m.is_file(), "Expected a regular file · {}", path.display());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            m.nlink() == 1,
            "Isolate hard-linked file {}",
            path.display()
        );
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            m.file_attributes() & 0x400 == 0,
            "Reparse point · {}",
            path.display()
        );
    }
    Ok(m)
}

#[derive(Debug, PartialEq, Eq)]
pub(in crate::desktop::ui) struct Snapshot {
    handle: Handle,
    pub(in crate::desktop::ui) bytes: Vec<u8>,
}
impl Snapshot {
    pub(in crate::desktop::ui) fn read(path: &Path, budget: &mut u64) -> Result<Self> {
        let size = ordinary(path)?.len();
        ensure!(
            size <= *budget,
            "Template input limit exceeded at {}",
            path.display()
        );
        let file = fs::File::open(path)?;
        let handle = Handle::from_file(file.try_clone()?)?;
        let mut bytes = vec![];
        file.take(size + 1).read_to_end(&mut bytes)?;
        ensure!(
            size == bytes.len() as u64 && handle == Handle::from_path(path)?,
            "File changed · {}",
            path.display()
        );
        *budget -= size;
        Ok(Self { handle, bytes })
    }
    pub(in crate::desktop::ui) fn fingerprint(&self) -> Result<String> {
        use sha2::{Digest, Sha256};
        use std::hash::{Hash, Hasher};
        let mut key = std::hash::DefaultHasher::new();
        self.handle.hash(&mut key);
        let created = self.handle.as_file().metadata()?.created().ok();
        Ok(format!(
            "{:016x}-{created:?}-{:x}",
            key.finish(),
            Sha256::digest(&self.bytes)
        ))
    }
    pub(in crate::desktop::ui) fn verify(&self, path: &Path) -> Result<()> {
        ensure!(
            &Self::read(path, &mut (self.bytes.len() as u64))? == self,
            "{} changed. Refresh and review again.",
            path.display()
        );
        Ok(())
    }
}

pub(in crate::desktop::ui) fn excluded(s: &str) -> bool {
    let s = s.to_lowercase();
    s.starts_with('.')
        || matches!(
            s.as_str(),
            "history"
                | "outputs"
                | "releases"
                | "output_manifest.json"
                | "release.json"
                | "__macosx"
                | "cvs"
                | "locks"
                | "target"
                | "node_modules"
        )
        || s.starts_with("project outputs")
        || s.ends_with(".lock")
}
fn generated(p: &Path) -> Result<bool> {
    for marker in ["output_manifest.json", "release.json"] {
        if p.join(marker).try_exists()? {
            return Ok(true);
        }
    }
    Ok(false)
}

#[derive(Default)]
struct Tree {
    files: Vec<PathBuf>,
    skipped: Vec<PathBuf>,
    errors: Vec<String>,
    count: usize,
}
impl Tree {
    fn walk(&mut self, path: &Path, depth: usize) -> Result<()> {
        reject_links(path)?;
        ensure!(
            depth <= MAX_DEPTH,
            "Too many subfolders at {}",
            path.display()
        );
        if generated(path)? {
            self.skipped.push(path.into());
            return Ok(());
        }
        for entry in
            fs::read_dir(path).with_context(|| format!("Cannot read {}", path.display()))?
        {
            self.count += 1;
            ensure!(
                self.count <= MAX_FILES,
                "Discovery limited to {MAX_FILES} entries"
            );
            let entry = entry?;
            let p = entry.path();
            if excluded(&entry.file_name().to_string_lossy()) || entry.file_type()?.is_symlink() {
                self.skipped.push(p);
            } else if entry.file_type()?.is_dir() {
                if let Err(e) = self.walk(&p, depth + 1) {
                    self.errors.push(format!("{e:#}"));
                    if self.count > MAX_FILES {
                        break;
                    }
                }
            } else if entry.file_type()?.is_file() {
                self.files.push(p);
            } else {
                self.skipped.push(p)
            }
        }
        Ok(())
    }
    fn complete(path: &Path) -> Result<Self> {
        let mut tree = Self::default();
        tree.walk(path, 0)?;
        ensure!(tree.errors.is_empty(), "{}", tree.errors.join("\n"));
        ensure!(!tree.skipped.iter().any(|p| p == path), "Generated folder");
        Ok(tree)
    }
}

fn project(path: &Path) -> bool {
    path.extension()
        .is_some_and(|x| eda_format::native::PROJECT.matches(x))
}

#[derive(Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    manifest: Arc<Snapshot>,
}
impl Entry {
    pub fn read(path: PathBuf, budget: &mut u64) -> Result<Self> {
        ensure!(project(&path), "Choose a saved .cfproj");
        let manifest = Arc::new(Snapshot::read(&path, budget)?);
        let name = manifest::parse_project(std::str::from_utf8(&manifest.bytes)?)?.name;
        Ok(Self {
            path,
            name,
            manifest,
        })
    }
    pub fn label(&self, root: &str) -> String {
        format!(
            "{}  ·  {}",
            self.name,
            self.path.strip_prefix(root).unwrap_or(&self.path).display()
        )
    }
    fn root(&self) -> &Path {
        self.path.parent().unwrap()
    }
    fn verify(&self) -> Result<()> {
        self.manifest.verify(&self.path)?;
        let local = self.root().join(".eda");
        reject_links(&local)?;
        let lock = local.join("owner.lock");
        for p in [&lock, &local.join("save-all.intent")] {
            match p.symlink_metadata() {
                Ok(_) => {
                    ordinary(p)?;
                    ensure!(p == &lock, "Interrupted save. Recover the source first.")
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }
    fn lock(&self) -> Result<eda_session::owner::ProjectLock> {
        self.verify()?;
        let lock = eda_session::owner::lock_project(&self.path).with_context(|| {
            format!(
                "Close the saved project before continuing · {}",
                self.path.display()
            )
        })?;
        self.verify()?;
        Ok(lock)
    }
}

#[derive(Default)]
pub(super) struct Catalog {
    pub entries: Vec<Entry>,
    pub sheets: Vec<PathBuf>,
    pub messages: Vec<String>,
}
pub(in crate::desktop::ui) fn project_directory(folder: &Path) -> bool {
    folder.ancestors().any(|p| {
        fs::read_dir(p).map_or(true, |mut entries| {
            entries.any(|e| match e {
                Ok(e) => project(&e.path()),
                Err(_) => true,
            })
        })
    })
}
pub(super) fn discover(root: &Path) -> Catalog {
    let mut tree = Tree::default();
    if let Err(e) = tree.walk(root, 0) {
        tree.errors.push(format!("{e:#}"))
    }
    tree.files.sort();
    let mut result = Catalog {
        messages: tree.errors,
        ..Default::default()
    };
    // Reserve entire project directories, including nested documents and
    // malformed projects. Explicit From File is still available there.
    let mut reserved = BTreeMap::new();
    for path in tree.files.iter().filter(|p| {
        super::defaults::schematic(p)
            || super::defaults::pcb(p)
            || super::defaults::job(p)
            || super::defaults::drawing(p)
            || super::defaults::footprint(p)
            || super::defaults::symbol(p)
    }) {
        let folder = path.parent().unwrap();
        if !*reserved
            .entry(folder)
            .or_insert_with(|| project_directory(folder))
        {
            result.sheets.push(path.clone());
        }
    }
    let mut budget = 32 * 1024 * 1024;
    for p in tree.files.into_iter().filter(|p| project(p)) {
        if result.entries.len() >= 256 {
            result
                .messages
                .push("Showing the first 256 templates".into());
            break;
        }
        match Entry::read(p.clone(), &mut budget) {
            Ok(e) => result.entries.push(e),
            Err(e) => result.messages.push(format!("{} · {e:#}", p.display())),
        }
    }
    result
}

pub(super) fn delete(entries: &[Entry], check: impl Fn() -> Result<()>) -> Result<()> {
    let mut locks = BTreeMap::new();
    for entry in entries {
        entry.verify()?;
        if !locks.contains_key(entry.root()) {
            locks.insert(entry.root(), entry.lock()?);
        }
    }
    for (i, entry) in entries.iter().enumerate() {
        entry
            .verify()
            .and_then(|()| check())
            .and_then(|()| Ok(fs::remove_file(&entry.path)?))
            .with_context(|| {
                let list = |slice: &[Entry]| {
                    slice
                        .iter()
                        .map(|e| e.path.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                format!(
                    "Deleted [{}]. Untouched [{}]",
                    list(&entries[..i]),
                    list(&entries[i..])
                )
            })?;
    }
    Ok(())
}

fn sensitive(s: &str) -> bool {
    let s = s.to_lowercase();
    [
        "credential",
        "secret",
        "passwd",
        "password",
        "token",
        "private",
        "api_key",
        "api-key",
        "access-key",
        "accesskey",
        "apikey",
        "auth.",
        "id_rsa",
        "keychain",
        "cookies",
        "access_key",
        "id_ed25519",
        "id_ecdsa",
        "id_dsa",
        "netrc",
    ]
    .iter()
    .any(|v| s.contains(v))
        || matches!(
            s.rsplit_once('.').map(|(_, x)| x),
            Some("pem" | "p12" | "pfx" | "key" | "jks" | "kdbx" | "keystore" | "env")
        )
}
pub(in crate::desktop::ui) fn check_support(name: &str) -> Result<()> {
    ensure!(
        !sensitive(name),
        "Possible credential file · {name}. Remove this attachment or Copy Files reference from the project before using Save Project As."
    );
    Ok(())
}
fn attachment(s: &str) -> bool {
    let s = s.to_lowercase();
    !sensitive(&s)
        && !s.split('/').any(excluded)
        && matches!(
            s.rsplit_once('.').map(|(_, x)| x),
            Some(
                "md" | "txt"
                    | "pdf"
                    | "json"
                    | "toml"
                    | "ini"
                    | "yaml"
                    | "yml"
                    | "csv"
                    | "xml"
                    | "cfg"
                    | "png"
                    | "jpg"
                    | "jpeg"
                    | "step"
                    | "stp"
                    | "svg"
            )
        )
}

// Discovery deliberately hides dotfiles, outputs and other non-candidates.
// Those names convey no ownership: even a hidden manifest can name the
// same document. Only reserved metadata stores are outside project space.
fn check_ownership(manifest: &Path, path: &Path, depth: usize, count: &mut usize) -> Result<()> {
    ensure!(
        depth <= MAX_DEPTH,
        "Folder nesting exceeds the ownership check limit"
    );
    reject_links(path)?;
    for entry in fs::read_dir(path)? {
        *count += 1;
        ensure!(
            *count <= MAX_FILES,
            "Folder exceeds the ownership check limit"
        );
        let entry = entry?;
        let p = entry.path();
        let kind = entry.file_type()?;
        ensure!(!kind.is_symlink(), "Linked entry · {}", p.display());
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            ensure!(
                p.symlink_metadata()?.file_attributes() & 0x400 == 0,
                "Reparse point · {}",
                p.display()
            );
        }
        ensure!(
            p == manifest || !project(&p),
            "Another project · {}",
            p.display()
        );
        if kind.is_dir()
            && !matches!(
                entry
                    .file_name()
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .as_str(),
                ".eda" | ".git" | ".hg" | ".svn" | "cvs" | "history" | "locks"
            )
        {
            check_ownership(manifest, &p, depth + 1, count)?;
        }
    }
    Ok(())
}

pub struct Preview {
    pub entry: Entry,
    pub(in crate::desktop::ui) state: ProjectState,
    files: BTreeMap<String, Snapshot>,
    pub optional: BTreeSet<String>,
    pub selected: BTreeSet<String>,
    pub omitted: Vec<String>,
    inventory: BTreeSet<PathBuf>,
    directories: BTreeMap<PathBuf, Handle>,
}
fn relative(root: &Path, p: &Path) -> Result<String> {
    Ok(p.strip_prefix(root)?
        .to_str()
        .context("Non-UTF-8 path")?
        .replace(std::path::MAIN_SEPARATOR, "/"))
}
impl Preview {
    pub fn load(entry: Entry) -> Result<Self> {
        Self::read(entry, false)
    }
    pub(in crate::desktop::ui) fn live(path: &Path) -> Result<Self> {
        Self::read(Entry::read(path.into(), &mut { MAX_BYTES })?, true)
    }
    fn read(entry: Entry, live: bool) -> Result<Self> {
        entry.verify()?;
        let root = entry.root();
        // Preview must not create lock files in an untouched template.
        let _lock = if !live && root.join(".eda/owner.lock").try_exists()? {
            Some(entry.lock()?)
        } else {
            None
        };
        let tree = Tree::complete(root)?;
        let manifest = manifest::parse_project(std::str::from_utf8(&entry.manifest.bytes)?)?;
        let mut required: BTreeSet<_> = manifest.documents.iter().map(|d| d.path.clone()).collect();
        if live {
            for n in manifest.attachments.values() {
                check_support(n)?;
            }
        }
        required.extend(
            manifest
                .attachments
                .values()
                .filter(|p| live || root.join(p).exists())
                .cloned(),
        );
        let mut budget = MAX_BYTES;
        let mut files = BTreeMap::new();
        let listed = tree
            .files
            .iter()
            .map(|p| relative(root, p))
            .collect::<Result<BTreeSet<_>>>()?;
        if live {
            for setup in fs::read_dir(root)? {
                let p = setup?.path();
                if p.extension()
                    .is_some_and(|x| eda_format::native::SIMULATION.matches(x))
                {
                    required.insert(relative(root, &p)?);
                }
            }
        }
        for path in &required {
            ensure!(
                listed.contains(path) && root.join(path) != entry.path,
                "Missing, excluded or linked document · {path}"
            );
            files.insert(path.clone(), Snapshot::read(&root.join(path), &mut budget)?);
        }
        entry.verify()?;
        let state = project_io::load_project(&entry.path)?;
        ensure!(state.manifest == manifest, "Source changed. Refresh.");
        for n in listed
            .iter()
            .filter(|n| eda_format::native::SIMULATION.accepts(n) && !n.contains('/'))
        {
            required.insert(n.clone());
        }
        for (profile, _) in release::jobs(&state) {
            for n in profile.copies {
                if live
                    && root.join(&n) != entry.path
                    && !manifest.documents.iter().any(|d| d.path == n)
                {
                    check_support(&n)?;
                }
                ensure!(
                    listed.contains(&n) && (required.contains(&n) || live || attachment(&n)),
                    "Missing or unsafe Copy Files dependency · {n}"
                );
                required.insert(n);
            }
        }
        let mut omitted = tree
            .skipped
            .iter()
            .map(|p| relative(root, p))
            .collect::<Result<Vec<_>>>()?;
        let mut optional = BTreeSet::new();
        for n in listed {
            if files.contains_key(&n) || root.join(&n) == entry.path {
                continue;
            }
            if !required.contains(&n) {
                if live || !attachment(&n) {
                    omitted.push(n);
                    continue;
                }
                optional.insert(n.clone());
            }
            ensure!(
                files.len() < 512,
                "Choose a smaller project (up to 512 supporting files)"
            );
            let snap = Snapshot::read(&root.join(&n), &mut budget)?;
            files.insert(n, snap);
        }
        release::check_source_assets(
            &state,
            files
                .iter()
                .filter(|(n, _)| eda_format::native::SIMULATION.accepts(n))
                .map(|(n, s)| (n.as_str(), s.bytes.as_slice())),
        )?;
        let mut directories = BTreeMap::new();
        if live {
            for file in files
                .keys()
                .map(|n| root.join(n))
                .chain([entry.path.clone()])
            {
                for dir in file.ancestors().skip(1) {
                    if directories.contains_key(dir) {
                        break;
                    }
                    if dir != root {
                        for marker in [".git", ".hg", ".svn"] {
                            ensure!(
                                !dir.join(marker).try_exists()?,
                                "Nested repository · {}",
                                dir.display()
                            );
                        }
                    }
                    directories.insert(dir.into(), Handle::from_path(dir)?);
                    if dir == root {
                        break;
                    }
                }
            }
        }
        let preview = Self {
            directories,
            inventory: tree.files.into_iter().collect(),
            entry,
            state,
            files,
            optional,
            selected: Default::default(),
            omitted,
        };
        preview.verify()?;
        Ok(preview)
    }
    pub fn parameters(&self) -> Result<Vec<Parameter>> {
        self.state.manifest.parameters().map_err(anyhow::Error::msg)
    }
    pub(in crate::desktop::ui) fn verify(&self) -> Result<()> {
        self.entry.verify()?;
        for (dir, id) in &self.directories {
            ensure!(
                Handle::from_path(dir)? == *id,
                "Folder changed · {}",
                dir.display()
            );
        }
        let tree = Tree::complete(self.entry.root())?;
        if !self.directories.is_empty() {
            let skipped = tree
                .skipped
                .iter()
                .map(|p| relative(self.entry.root(), p))
                .collect::<Result<BTreeSet<_>>>()?;
            ensure!(
                skipped
                    == self
                        .omitted
                        .iter()
                        .filter(|n| !self.inventory.contains(&self.entry.root().join(n)))
                        .cloned()
                        .collect(),
                "Exclusions changed. Review again."
            );
        }
        ensure!(
            tree.files.into_iter().collect::<BTreeSet<_>>() == self.inventory,
            "Source inventory changed. Refresh and review again."
        );
        for (n, s) in &self.files {
            s.verify(&self.entry.root().join(n))?;
        }
        Ok(())
    }
    pub fn recheck(&self) -> Result<()> {
        self.verify()?;
        if self.entry.root().join(".eda/owner.lock").try_exists()? {
            drop(self.entry.lock()?);
        }
        Ok(())
    }
    pub fn isolated(&self) -> Result<()> {
        self.verify()?;
        check_ownership(&self.entry.path,self.entry.root(),0,&mut 0)
            .context("Cannot establish exclusive ownership. Isolate the project in its own folder before Edit.")?;
        let root = self.entry.root().canonicalize()?;
        for ancestor in root.ancestors().skip(1) {
            for p in
                fs::read_dir(ancestor).context("Cannot verify ownership. Isolate the project.")?
            {
                ensure!(
                    !project(&p?.path()),
                    "Isolate the project outside other project folders before Edit"
                );
            }
        }
        Ok(())
    }
    pub fn targets(&self, name: Option<&str>) -> BTreeMap<String, String> {
        self.files
            .keys()
            .filter(|n| !self.optional.contains(*n) || self.selected.contains(*n))
            .map(|n| {
                let mut target = n.clone();
                if let Some(name) = name
                    && self.state.manifest.documents.iter().any(|d| d.path == *n)
                {
                    let start = n.rfind('/').map_or(0, |i| i + 1);
                    target.replace_range(start.., &n[start..].replace("[ProjectName]", name));
                }
                (n.clone(), target)
            })
            .collect()
    }
    fn destination(&self, path: &Path, names: &BTreeMap<String, String>) -> Result<()> {
        let folder = path.parent().context("Missing destination")?;
        ensure!(
            !folder
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir)),
            "Choose a path without .."
        );
        release::available(folder)?;
        let absolute = std::path::absolute(folder)?;
        release::check_names(&[relative(
            folder.parent().context("Missing destination parent")?,
            folder,
        )?])?;
        let source = self.entry.root().canonicalize()?;
        let ancestor = absolute
            .ancestors()
            .find(|p| p.exists())
            .context("Missing destination parent")?;
        let resolved = ancestor
            .canonicalize()?
            .join(absolute.strip_prefix(ancestor)?);
        ensure!(
            !resolved.starts_with(&source) && !source.starts_with(&resolved),
            "Choose a destination outside the source tree"
        );
        let mut files = vec![relative(folder, path)?];
        files.extend(names.values().cloned());
        release::check_names(&files)?;
        for n in files {
            ensure!(
                !n.split('/').any(excluded) && absolute.join(&n).as_os_str().len() < 260,
                "Reserved or too long · {n}"
            );
        }
        Ok(())
    }
    pub fn copy(
        &self,
        path: &Path,
        overrides: Option<(&str, &[Parameter])>,
        before_publish: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<()> {
        self.copy_mode(path, overrides, None, before_publish)
    }
    pub fn copy_mode(
        &self,
        path: &Path,
        overrides: Option<(&str, &[Parameter])>,
        mode: Option<bool>,
        before_publish: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<()> {
        let _lock = self.entry.lock()?;
        self.verify()?;
        let names = self.targets(overrides.map(|(name, _)| name));
        self.publish(
            path,
            names,
            overrides.map(|(name, p)| (name, Some(p))),
            mode,
            before_publish,
        )
    }
    pub(in crate::desktop::ui) fn live_names(
        &self,
        name: &str,
    ) -> Result<BTreeMap<String, String>> {
        let mut names = self.targets(None);
        let setup = eda_format::native::default_setup(&self.entry.path)?;
        let default = relative(self.entry.root(), &setup)?;
        let new = format!(
            "{}.{}",
            eda_format::native::PROJECT.stem(name),
            setup.extension().unwrap().to_string_lossy()
        );
        if new != default {
            ensure!(
                !names
                    .keys()
                    .any(|n| eda_format::native::SIMULATION.accepts(n)
                        && !n.contains('/')
                        && eda_format::native::SIMULATION
                            .stem(n)
                            .eq_ignore_ascii_case(eda_format::native::PROJECT.stem(name))
                        && n != &default),
                "Secondary setup would become the default · {new}"
            );
        }
        if let Some(to) = names.get_mut(&default) {
            *to = new;
        }
        Ok(names)
    }
    pub(in crate::desktop::ui) fn publish_live(
        &self,
        path: &Path,
        name: &str,
        before_publish: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<()> {
        ensure!(!self.directories.is_empty(), "Expected live source");
        self.verify()?;
        self.publish(
            path,
            self.live_names(name)?,
            Some((name, None)),
            None,
            before_publish,
        )
    }
    fn publish(
        &self,
        path: &Path,
        names: BTreeMap<String, String>,
        overrides: Option<(&str, Option<&[Parameter]>)>,
        mode: Option<bool>,
        before_publish: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<()> {
        self.destination(path, &names)?;
        let mut state = self.state.clone();
        if let Some(managed) = mode {
            if !managed
                && state
                    .manifest
                    .constraints
                    .iter()
                    .chain(&state.pcb.applied_constraints)
                    .any(|c| c.scope_kind == "class")
            {
                anyhow::bail!(
                    "Template contains synchronized classes. Select Constraint Management to retain them."
                );
            }
            if managed && state.manifest.managed() != Some(true) {
                eda_engine::requirements::compatible(&state).map_err(anyhow::Error::msg)?;
            }
            if state.manifest.managed().is_none()
                && state
                    .manifest
                    .constraints
                    .iter()
                    .chain(&state.pcb.applied_constraints)
                    .any(|c| c.rule_id == "DRC_TRACK_WIDTH" && c.scope_kind == "project")
            {
                state.manifest.extensions.insert(
                    "extension.legacy_power_width".into(),
                    std::collections::BTreeMap::from([("version".into(), "1".into())]),
                );
            }
            state.manifest.set_workflow(managed);
        }
        let old = state.manifest.id;
        state.manifest.id = Id::new_v4();
        if let Some((name, parameters)) = overrides {
            state.manifest.name = name.into();
            if let Some(parameters) = parameters {
                state
                    .manifest
                    .set_parameters(parameters)
                    .map_err(anyhow::Error::msg)?;
            } else {
                for n in state.manifest.attachments.values_mut() {
                    *n = names[n].clone();
                }
            }
        }
        for d in &mut state.manifest.documents {
            d.path = names[&d.path].clone();
        }
        for c in state
            .manifest
            .constraints
            .iter_mut()
            .chain(&mut state.pcb.applied_constraints)
        {
            if c.scope_kind == "project" {
                ensure!(c.scope_id == old, "Unresolved project rule");
                c.scope_id = state.manifest.id;
            }
        }
        if let Some(l) = &mut state.output_job.layout {
            for p in std::iter::once(&mut l.active).chain(l.inactive.iter_mut().map(|(p, _)| p)) {
                for n in &mut p.copies {
                    *n = if self.entry.root().join(&*n) == self.entry.path {
                        relative(path.parent().unwrap(), path)?
                    } else {
                        names
                            .get(n)
                            .with_context(|| format!("Unresolved Copy Files input · {n}"))?
                            .clone()
                    };
                }
                release::check_names(&p.copies)?;
            }
        }
        eda_engine::outputs::prepare_template_outputs(&self.state, &mut state)?;
        super::super::startup::stage_files(
            path,
            |staged| {
                let folder = staged.parent().unwrap();
                let mut rendered = vec![(
                    staged.to_owned(),
                    manifest::write_project(&state.manifest)?.into_bytes(),
                )];
                for (from, to) in &names {
                    let document = self
                        .state
                        .manifest
                        .documents
                        .iter()
                        .find(|d| &d.path == from);
                    let bytes = match document.map(|d| d.kind) {
                        Some(DocumentKind::Drawing) => {
                            let id = document.unwrap().id;
                            if state.drawings[&id] != self.state.drawings[&id] {
                                serde_json::to_vec_pretty(&state.drawings[&id])?
                            } else {
                                self.files[from].bytes.clone()
                            }
                        }
                        Some(DocumentKind::Pcb) if state.pcb != self.state.pcb => {
                            project_io::render_rebound_board(
                                &self.entry.root().join(from),
                                folder,
                                &state,
                            )?
                        }
                        Some(DocumentKind::OutputJob)
                            if state.output_job != self.state.output_job =>
                        {
                            manifest::write_output_job(&state.output_job)?.into_bytes()
                        }
                        _ => self.files[from].bytes.clone(),
                    };
                    rendered.push((folder.join(to), bytes));
                }
                Ok(rendered)
            },
            |staged| {
                before_publish(staged)?;
                self.verify()?;
                self.destination(path, &names)?;
                ensure!(
                    project_io::load_project(staged)? == state,
                    "Staged project differs from the reviewed source"
                );
                Ok(())
            },
        )
    }
}

#[cfg(test)]
mod tests;
