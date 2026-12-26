//! Legacy readers lower into the same checked record tree as current designs.
//! Never open project commands, search paths or installed libraries.
use super::*;
use sha2::{Digest, Sha256};
use std::io::Read;
mod pcb;
mod sheet;
pub(super) fn children(data: &str) -> Result<Vec<String>> {
    let mut lines = data.lines().map(str::trim).filter(|l| !l.is_empty());
    let mut paths = vec![];
    while let Some(line) = lines.next() {
        if line == "$Sheet" {
            paths.push(property(&sheet::sheet(&mut lines)?, "Sheetfile")?.to_owned())
        }
    }
    Ok(paths)
}
mod symbols;
pub(super) use pcb::{normalize, pcb_rules, policy, review};
pub(crate) use symbols::library;

pub(crate) fn ext(path: &Path, key: &str) -> bool {
    path.extension()
        .is_some_and(|v| v.eq_ignore_ascii_case(key))
}
pub(crate) fn old(path: &Path) -> bool {
    ext(path, "pro") || ext(path, "sch")
}
const LIMIT: u64 = 8 << 20;
pub(crate) fn read(path: &Path) -> Result<String> {
    let mut data = String::new();
    ensure!(path.is_file(), "Expected a regular file {}", path.display());
    fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_string(&mut data)?;
    ensure!(
        data.len() <= LIMIT as usize,
        "{} exceeds 8 MiB",
        path.display()
    );
    super::batch::observe(path, data.as_bytes());
    Ok(data)
}

#[derive(Clone, PartialEq)]
enum ModelDigest {
    Missing,
    Denied,
    Present([u8; 32]),
}
fn model_digest(root: &Path, reference: &str) -> Result<ModelDigest> {
    Ok(match models::lookup(root, reference)? {
        models::ModelData::Missing => ModelDigest::Missing,
        models::ModelData::Denied => ModelDigest::Denied,
        models::ModelData::Present(data) => ModelDigest::Present(Sha256::digest(data).into()),
    })
}

#[derive(Default, Clone)]
pub(crate) struct Snapshot {
    models: BTreeMap<(PathBuf, String), ModelDigest>,
    // Keep the selected path for rechecks, including any parent redirects.
    // Windows canonical paths use verbatim prefixes even for ordinary inputs.
    files: BTreeMap<PathBuf, Option<(PathBuf, [u8; 32])>>,
    total: usize,
    watched: BTreeSet<PathBuf>,
}
impl Snapshot {
    pub(super) fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.files.keys()
    }
    // Use the same M8P path policy and byte limits as the model reader.
    // Embedded assets are already covered by the board digest.
    pub(super) fn capture_models(&mut self, doc: &Node, root: &Path) -> Result<()> {
        for n in doc
            .children("footprint")
            .flat_map(|fp| fp.children("model"))
        {
            let reference = n.atom(1)?.replace('\\', "/");
            ensure!(reference.len() <= 4096, "Model reference too long");
            if reference.starts_with("kicad-embed://") || !kicad::supported_model(&reference) {
                continue;
            }
            if let std::collections::btree_map::Entry::Vacant(e) =
                self.models.entry((root.to_owned(), reference.clone()))
            {
                e.insert(
                    model_digest(root, &reference)
                        .with_context(|| format!("Check 3D model {reference} and retry"))?,
                );
            }
        }
        Ok(())
    }
    pub(crate) fn capture(&mut self, path: &Path) -> Result<String> {
        let path = std::path::absolute(path)?;
        ensure!(
            !path.symlink_metadata()?.is_symlink(),
            "Use a regular file instead of a link at {}",
            path.display()
        );
        let resolved = path.canonicalize()?;
        #[cfg(unix)]
        ensure!(resolved == path, "Use a direct path to {}", path.display());
        let data = read(&path).with_context(|| format!("Check {} and retry", path.display()))?;
        let digest = Some((resolved, Sha256::digest(&data).into()));
        if let Some(old) = self.files.insert(path.clone(), digest.clone()) {
            ensure!(old == digest, "{} changed. Rescan.", path.display());
        } else {
            self.total += data.len();
            ensure!(
                self.total <= 32 << 20 && self.files.len() <= 4096,
                "Legacy sources exceed 32 MiB or 4096 files"
            );
        }
        Ok(data)
    }
    fn watch(&mut self, path: &Path) -> Result<()> {
        self.watched.insert(path.into());
        if !path.try_exists()? {
            super::batch::missing(path);
            self.files.insert(path.into(), None);
        }
        Ok(())
    }
    pub(crate) fn check(&self) -> Result<()> {
        for ((root, reference), digest) in &self.models {
            ensure!(
                root.canonicalize()? == *root,
                "Model folder moved. Go Back and rescan."
            );
            let current = model_digest(root, reference)
                .with_context(|| format!("Check 3D model {reference} and rescan"))?;
            ensure!(
                current == *digest,
                "3D model {reference} changed. Go Back and rescan."
            );
        }
        for path in &self.watched {
            let dir = path.parent().context("Missing source directory")?;
            ensure!(
                dir.canonicalize()? == dir,
                "{} moved. Go Back and rescan.",
                dir.display()
            );
            ensure!(
                sibling(path)? == *path,
                "{} changed. Go Back and rescan.",
                path.display()
            );
        }
        for (path, digest) in &self.files {
            let current = match (path.symlink_metadata(), digest) {
                (Err(e), None) if e.kind() == std::io::ErrorKind::NotFound => continue,
                (Ok(m), Some((resolved, expected)))
                    if m.is_file() && path.canonicalize()? == *resolved =>
                {
                    Sha256::digest(read(path)?).as_slice() == expected
                }
                _ => bail!(
                    "{} moved or unavailable. Go Back and rescan.",
                    path.display()
                ),
            };
            ensure!(current, "{} changed. Go Back and rescan.", path.display());
        }
        Ok(())
    }
}
fn sibling(path: &Path) -> Result<PathBuf> {
    let parent = path.parent().context("Missing parent")?;
    let mut matches = fs::read_dir(parent)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_stem() == path.file_stem()
                && p.extension()
                    .zip(path.extension())
                    .is_some_and(|(x, y)| x.eq_ignore_ascii_case(y))
        });
    let found = matches.next().unwrap_or_else(|| path.to_owned());
    ensure!(
        matches.next().is_none(),
        "Ambiguous filenames for {}. Rename and retry.",
        path.display()
    );
    Ok(found)
}
pub(super) fn inside(root: &Path, path: &Path) -> Result<()> {
    let relative = path.strip_prefix(root)?;
    let mut p = root.to_path_buf();
    for c in relative.components() {
        if c == std::path::Component::ParentDir && p != root {
            p.pop();
            continue;
        }
        ensure!(
            matches!(c, std::path::Component::Normal(_)),
            "Unsafe path {}",
            path.display()
        );
        p.push(c);
        match p.symlink_metadata() {
            Ok(m) => ensure!(!m.is_symlink(), "Unsafe link {}", p.display()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
pub(super) struct Files {
    pub sheet: PathBuf,
    pub board: PathBuf,
    pub snapshot: Snapshot,
    pub notes: BTreeSet<String>,
    defs: BTreeMap<String, (PathBuf, Node)>,
    pub caches: BTreeSet<PathBuf>,
    used: usize,
    resolved: BTreeMap<String, (String, PathBuf)>,
}
pub fn companions(project: &Path) -> Result<Vec<PathBuf>> {
    ensure!(
        !old(project) || !project.symlink_metadata()?.is_symlink(),
        "Select the original KiCad file instead of a link"
    );
    let project = project.canonicalize()?;
    Ok(match Input::detect(&project)? {
        Input::Project => {
            let files = Files::new(&project)?;
            vec![project, files.sheet, files.board]
        }
        Input::Schematic if ext(&project, "sch") => {
            ensure!(
                sheet::header(&read(&project)?),
                "Expected a KiCad EESchema schematic header. Select a KiCad .sch file."
            );
            vec![project]
        }
        _ => vec![project],
    })
}
impl Files {
    pub fn new(project: &Path) -> Result<Self> {
        let mut files = Self {
            sheet: project.with_extension("kicad_sch"),
            board: project.with_extension("kicad_pcb"),
            snapshot: Default::default(),
            notes: Default::default(),
            defs: Default::default(),
            caches: Default::default(),
            used: 0,
            resolved: BTreeMap::new(),
        };
        if ext(project, "kicad_pcb") {
            files.board = project.into();
        }
        if ext(project, "kicad_sch") || ext(project, "sch") {
            files.sheet = project.into();
        }
        let root = project.parent().context("Missing project folder")?;
        if ext(project, "pro") {
            let data = files.snapshot.capture(project)?;
            let mut known = false;
            let mut declared = BTreeMap::new();
            for line in data.trim_start_matches('\u{feff}').lines().map(str::trim) {
                if line.is_empty() || line.starts_with(['#', ';']) {
                    continue;
                }
                if line.starts_with('[') && line.ends_with(']') {
                    known |= matches!(line, "[eeschema]" | "[pcbnew]" | "[eeschema/libraries]");
                    continue;
                }
                let (key, value) = line.split_once('=').context("Invalid KiCad .pro setting")?;
                let key = key.trim();
                if matches!(key, "RootSch" | "BoardNm") && !value.trim().is_empty() {
                    let value = value.trim();
                    ensure!(
                        !value.contains([':', '\\'])
                            && Path::new(value).components().all(|c| matches!(
                                c,
                                std::path::Component::Normal(_) | std::path::Component::CurDir
                            )),
                        "Unsafe {key}={value}. Use a project-local path and retry."
                    );
                    ensure!(
                        declared.insert(key, root.join(value)).is_none(),
                        "Duplicate {key}. Resolve the project settings and retry."
                    );
                }
            }
            ensure!(
                known || declared.contains_key("RootSch"),
                "Expected a KiCad .pro project with [eeschema] or [pcbnew] settings"
            );
            files.notes.insert("Review unresolved legacy project settings. Only RootSch and BoardNm select designs. Board rules come from the PCB. Global paths, commands, plotting presets and other .pro settings are not imported.".into());
            for (key, extension, dst) in [
                ("RootSch", "sch", &mut files.sheet),
                ("BoardNm", "kicad_pcb", &mut files.board),
            ] {
                let default = project.with_extension(extension);
                let selected = declared.get(key).unwrap_or(&default);
                inside(root, selected)?;
                let selected = if key == "BoardNm" && ext(selected, "brd") {
                    files.notes.insert(format!("Stale BoardNm={} (.brd unsupported). Review the matching .kicad_pcb selection.",selected.strip_prefix(root)?.display()));
                    selected.with_extension(extension)
                } else {
                    selected.clone()
                };
                ensure!(
                    ext(&selected, extension),
                    "Check {key}. Expected .{extension}"
                );
                *dst = sibling(&selected)?;
                inside(root, dst)?;
                let default = sibling(&default)?;
                files.snapshot.watch(&default)?;
                files.snapshot.watch(dst)?;
                ensure!(
                    *dst == default || !default.try_exists()?,
                    "Conflicting {key} candidates {} and {}. Resolve and retry.",
                    default.display(),
                    dst.display()
                );
                ensure!(
                    !declared.contains_key(key) || dst.is_file(),
                    "Missing {key} {}. Restore and retry.",
                    dst.display()
                );
            }
            let modern = sibling(&files.sheet.with_extension("kicad_sch"))?;
            files.snapshot.watch(&modern)?;
            ensure!(
                !modern.try_exists()?,
                "Conflicting legacy and modern root schematics for {}. Separate the generations and retry.",
                files.sheet.display()
            );
        }
        if ext(project, "kicad_pro") {
            files.sheet = sibling(&files.sheet)?;
            files.board = sibling(&files.board)?;
            inside(root, &files.board)?;
        }
        Ok(files)
    }
    pub fn libraries(&mut self, project: &Path, files: &[PathBuf]) -> Result<()> {
        let root = project.parent().context("Missing project folder")?;
        for path in files.iter().filter(|f| ext(f, "lib")) {
            self.load(path)?;
        }
        for source in [project, &self.sheet.clone()] {
            let cache = sibling(&source.with_file_name(format!(
                "{}-cache.lib",
                source.file_stem().unwrap().to_string_lossy()
            )))?;
            inside(root, &cache)?;
            self.snapshot.watch(&cache)?;
            if cache.try_exists()? {
                self.load(&cache)?;
                self.caches.insert(cache.strip_prefix(root)?.into());
            }
        }
        Ok(())
    }
    fn load(&mut self, path: &Path) -> Result<()> {
        let path = std::path::absolute(path)?;
        if self.snapshot.files.contains_key(&path) {
            return Ok(());
        }
        let data = self.snapshot.capture(&path)?;
        let lib = library(&data).with_context(|| format!("Check {} and retry", path.display()))?;
        for def in lib.children("symbol") {
            let key = def.atom(1)?;
            ensure!(
                self.defs
                    .insert(key.into(), (path.clone(), def.clone()))
                    .is_none(),
                "Duplicate symbol {key} in {}. Remove conflicting library and retry.",
                path.display()
            );
        }
        Ok(())
    }
    pub fn sheet(&mut self, root: &Path, file: &Path) -> Result<Node> {
        let data = self.snapshot.capture(file)?;
        sheet::parse(self, &data, file.strip_prefix(root)?)
            .with_context(|| format!("Check legacy schematic {} and retry", file.display()))
    }
}
fn atom(v: impl ToString) -> Node {
    Node::Atom(v.to_string())
}
fn list(tag: &str, v: impl IntoIterator<Item = Node>) -> Node {
    Node::List(std::iter::once(atom(tag)).chain(v).collect())
}
fn field(tag: &str, v: impl ToString) -> Node {
    list(tag, [atom(v)])
}
fn mil(s: &str) -> Result<Node> {
    let v = s.parse::<i32>()?;
    ensure!(
        v.unsigned_abs() <= 1_000_000,
        "Coordinate {s} mil outside supported range"
    );
    let n = i64::from(v) * 254;
    Ok(atom(format!(
        "{}{}.{:04}",
        if n < 0 { "-" } else { "" },
        n.abs() / 10000,
        n.abs() % 10000
    )))
}
fn point(tag: &str, x: &str, y: &str) -> Result<Node> {
    Ok(list(tag, [mil(x)?, mil(y)?]))
}
fn at(x: &str, y: &str, a: i32) -> Result<Node> {
    Ok(list("at", [mil(x)?, mil(y)?, atom(a)]))
}
fn tokens(line: &str) -> Result<Vec<String>> {
    let mut parts = vec![];
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        let mut word = String::new();
        if c == '"' {
            loop {
                match chars.next().context("Unclosed quote")? {
                    '"' => break,
                    '\\' if matches!(chars.peek(), Some('"' | '\\')) => {
                        word.push(chars.next().unwrap())
                    }
                    c => word.push(c),
                }
            }
            ensure!(
                chars.peek().is_none_or(|c| c.is_whitespace()),
                "Invalid quoted token"
            );
        } else {
            word.push(c);
            while chars.peek().is_some_and(|c| !c.is_whitespace()) {
                word.push(chars.next().unwrap());
            }
        }
        parts.push(word);
    }
    Ok(parts)
}
fn effects(size: &str, hidden: bool, h: &str, v: &str) -> Result<Node> {
    let mut font = vec![point("size", size, size)?];
    if v.as_bytes().get(1) == Some(&b'I') {
        font.push(field("italic", "yes"))
    }
    if v.as_bytes().get(2) == Some(&b'B') {
        font.push(field("bold", "yes"))
    }
    let mut data = vec![list("font", font)];
    let mut align = vec![];
    match h {
        "L" => align.push(atom("left")),
        "R" => align.push(atom("right")),
        "C" => (),
        _ => bail!("Bad alignment {h}"),
    }
    match v.chars().next() {
        Some('T') => align.push(atom("top")),
        Some('B') => align.push(atom("bottom")),
        Some('C') => (),
        _ => bail!("Bad alignment {v}"),
    }
    if !align.is_empty() {
        data.push(list("justify", align))
    }
    if hidden {
        data.push(field("hide", "yes"))
    }
    Ok(list("effects", data))
}
fn prop(index: usize, name: Option<&String>) -> String {
    ["Reference", "Value", "Footprint", "Datasheet"]
        .get(index)
        .map(|s| s.to_string())
        .or_else(|| name.cloned())
        .unwrap_or_else(|| format!("Field{index}"))
}
fn timestamp(s: &str) -> Result<Id> {
    ensure!(
        s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid timestamp {s}"
    );
    let id = Id::from_u128(u32::from_str_radix(s, 16)?.into());
    ensure!(!id.is_nil(), "Missing timestamp");
    Ok(id)
}
fn identity(s: &str) -> Id {
    uuid::Builder::from_custom_bytes(Sha256::digest(s)[..16].try_into().unwrap()).into_uuid()
}

// Package attributes may be populated on just one unit. Never let file order
// choose between competing bindings, even when the board path points elsewhere.
pub(super) fn merge_units(report: &mut Inspection) -> Result<()> {
    let mut packages = BTreeMap::<String, BTreeMap<String, String>>::new();
    for s in report
        .symbols
        .values()
        .filter(|s| !s.reference.starts_with('#'))
    {
        let attrs = packages.entry(s.reference.clone()).or_default();
        for (key, value) in s
            .parameters
            .iter()
            .map(|(k, v)| (k.as_str(), v))
            .chain([("Footprint", &s.footprint), ("Value", &s.value)])
        {
            if references::relevant(key) || !matches!(value.trim(), "" | "~") {
                ensure!(
                    attrs
                        .insert(key.into(), value.clone())
                        .is_none_or(|old| old == *value),
                    "{} · conflicting {key} on {} unit {}. Reconcile package fields and retry.",
                    s.sheet_file.display(),
                    s.reference,
                    s.unit
                );
            }
        }
    }
    for s in report.symbols.values_mut() {
        if let Some(attrs) = packages.get(&s.reference) {
            for (key, value) in attrs {
                match key.as_str() {
                    "Footprint" => s.footprint.clone_from(value),
                    "Value" => s.value.clone_from(value),
                    _ => {
                        s.parameters.insert(key.clone(), value.clone());
                    }
                }
            }
            s.datasheet = s.parameters.get("Datasheet").cloned();
        }
    }
    Ok(())
}
