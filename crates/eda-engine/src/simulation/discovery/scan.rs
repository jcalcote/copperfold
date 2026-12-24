//! Bound directory enumeration before sorting. An over-budget directory
//! contributes no arbitrary filesystem-order prefix.
use super::*;
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

const MAX_ENTRIES: usize = 4096;
const MAX_MODELS: usize = 1024;
const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_FILES: usize = 512;
const MAX_DEPTH: usize = 12;
pub const MAX_INSTALLED: usize = 128;

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Libraries {
    pub folder: Option<PathBuf>,
    pub installed: Vec<PathBuf>,
    pub show: bool,
}
#[derive(Default)]
pub struct Scan {
    pub cancelled: AtomicBool,
    pub progress: AtomicUsize,
}
impl Scan {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
    pub fn run(&self, libraries: &Libraries, index: Index) -> Option<Index> {
        self.run_confirmed(libraries, index, &BTreeMap::new())
    }
    pub fn run_confirmed(
        &self,
        libraries: &Libraries,
        mut index: Index,
        confirmed: &BTreeMap<PathBuf, String>,
    ) -> Option<Index> {
        let mut job = Job {
            scan: self,
            confirmed,
            index: &mut index,
            remaining: MAX_ENTRIES,
            files: 0,
            bytes: 0,
        };
        if let Some(path) = &libraries.folder {
            job.directory(path, 0);
        }
        if libraries.installed.len() > MAX_INSTALLED {
            job.index.limit("Installed file limit (128)");
        }
        for path in libraries.installed.iter().take(MAX_INSTALLED) {
            if self.cancelled.load(Ordering::Relaxed) {
                return None;
            }
            job.file(path, Tier::Installed);
        }
        let mut valid = vec![];
        for mut entry in std::mem::take(&mut index.entries) {
            if self.cancelled.load(Ordering::Relaxed) {
                return None;
            }
            match spice::definition(&entry.asset) {
                Ok(def) => {
                    entry.terminals = def.terminals.len();
                    entry.required = entry.terminals - usize::from(def.is_mosfet());
                    valid.push(entry);
                }
                Err(e) => index.note(&format!("Rejected {} · {e:#}", entry.origin.label)),
            }
        }
        valid.sort_by(|a, b| {
            (
                a.origin.tier,
                &a.origin.path,
                &a.origin.label,
                &a.asset.definition,
                &a.asset.sha256,
            )
                .cmp(&(
                    b.origin.tier,
                    &b.origin.path,
                    &b.origin.label,
                    &b.asset.definition,
                    &b.asset.sha256,
                ))
        });
        let mut seen = BTreeMap::new();
        for e in &valid {
            if let Some(first) = seen.insert(
                (&e.asset.sha256, &e.asset.definition, &e.asset.pin_hints),
                &e.origin.label,
            ) {
                index.note(&format!(
                    "Duplicate {} · {first} and {}",
                    e.asset.definition, e.origin.label
                ));
            }
        }
        index.entries = valid;
        (!self.cancelled.load(Ordering::Relaxed)).then_some(index)
    }
}

impl Index {
    fn note(&mut self, msg: &str) {
        if self.diagnostics.len() < 100 {
            self.diagnostics.push(msg.chars().take(512).collect());
        } else {
            self.omitted += 1;
        }
    }
    fn limit(&mut self, msg: &str) {
        self.incomplete = true;
        self.note(msg);
    }
    /// Bounded snapshot for the worker. Never clone unrelated CAD or PDF assets.
    pub fn project(symbols: &[Symbol]) -> Self {
        let mut index = Index::default();
        let mut bytes = 0;
        if symbols.len() > MAX_ENTRIES {
            index.limit("Project truncated after 4096 symbols");
        }
        for s in symbols.iter().take(MAX_ENTRIES) {
            let Some(o) = &s.import else { continue };
            let tier = match o.provider.as_str() {
                "datasheets" | "easyeda" | "mouser" | "digikey" | "supplier" => Tier::Acquired,
                _ => Tier::Project,
            };
            for asset in &o.spice_models {
                if index.entries.len() >= MAX_MODELS || bytes + asset.contents.len() > MAX_BYTES {
                    index.limit("Project attachment budget reached (1024 models or 16 MiB)");
                    return index;
                }
                bytes += asset.contents.len();
                let device = Device::symbol(s);
                let label = format!(
                    "{} · {} · {} · {} {} {}",
                    o.provider, s.name, asset.source, device.maker, device.mpn, device.package
                );
                index.entries.push(Entry {
                    origin: Origin {
                        tier,
                        path: None,
                        device: Some(device),
                        label,
                    },
                    asset: asset.clone(),
                    terminals: 0,
                    required: 0,
                });
            }
        }
        index
    }
}
struct Job<'a> {
    scan: &'a Scan,
    confirmed: &'a BTreeMap<PathBuf, String>,
    index: &'a mut Index,
    remaining: usize,
    files: usize,
    bytes: usize,
}
impl Job<'_> {
    fn directory(&mut self, path: &Path, depth: usize) {
        if self.remaining == 0 || depth > MAX_DEPTH {
            self.index.limit(&format!(
                "Directory limit (4096 entries, 12 levels) · {}",
                path.display()
            ));
            return;
        }
        let entries = match list(path, &mut self.remaining) {
            Ok(entries) => entries,
            Err(e) => {
                self.index
                    .limit(&format!("Skipped folder {} · {e:#}", path.display()));
                return;
            }
        };

        for p in entries {
            if self.scan.cancelled.load(Ordering::Relaxed) {
                return;
            }
            self.scan.progress.fetch_add(1, Ordering::Relaxed);
            match fs::symlink_metadata(&p) {
                Ok(m) if linked(&m) => self
                    .index
                    .note(&format!("Skipped symbolic link {}", p.display())),
                Ok(m) if m.is_dir() => self.directory(&p, depth + 1),
                Ok(m) if m.is_file() => {
                    if supported(&p) {
                        self.file(&p, Tier::Local);
                    }
                }
                Ok(_) => self
                    .index
                    .note(&format!("Skipped special file {}", p.display())),
                Err(e) => self
                    .index
                    .note(&format!("Cannot inspect {} · {e}", p.display())),
            }
        }
    }
    fn file(&mut self, path: &Path, tier: Tier) {
        self.files += 1;
        if self.files > MAX_FILES
            || self.bytes >= MAX_BYTES
            || self.index.entries.len() >= MAX_MODELS * 2
        {
            self.index
                .limit("Library scan truncated · file, byte or definition limit");
            return;
        }
        self.index.inspected += 1;
        self.scan.progress.fetch_add(1, Ordering::Relaxed);
        let acquired = preview(path).and_then(|p| {
            let digest = self.confirmed.get(path).map(String::as_str);
            if !p.encoding.is_utf8() && digest != Some(&p.sha256) {
                self.bytes += p.contents.len();
                if self.bytes <= MAX_BYTES {
                    self.index.legacy.insert(path.to_owned(), p);
                } else {
                    self.index.limit("Scan preview limit · 16 MiB");
                }
                ensure!(
                    digest.is_none(),
                    "Source changed · confirm Windows-1252 again"
                );
                anyhow::bail!("Confirm Windows-1252 under Sources & diagnostics");
            }
            p.discover(digest.filter(|_| !p.encoding.is_utf8()))
        });
        match acquired {
            Ok(assets) => {
                let size = assets.iter().map(|a| a.contents.len()).sum::<usize>();
                self.bytes += size;
                if self.bytes > MAX_BYTES
                    || self.index.entries.len() + assets.len() > MAX_MODELS * 2
                {
                    self.index
                        .limit("Library scan truncated · byte or definition limit");
                    return;
                }
                for asset in assets {
                    self.index.entries.push(Entry {
                        asset,
                        origin: Origin {
                            tier,
                            path: Some(path.into()),
                            device: None,
                            label: path.display().to_string(),
                        },
                        terminals: 0,
                        required: 0,
                    });
                }
            }
            Err(e) => self
                .index
                .note(&format!("Rejected {} · {e:#}", path.display())),
        }
    }
}

fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            spice::EXTENSIONS
                .iter()
                .any(|x| ext.eq_ignore_ascii_case(x))
        })
}
fn linked(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    m.is_symlink()
}
pub fn read(path: &Path) -> Result<Vec<SpiceAsset>> {
    preview(path)?.discover(None)
}
pub fn preview(path: &Path) -> Result<spice::Preview> {
    ensure!(supported(path), "Unsupported extension");
    check(path)?;
    let meta = fs::symlink_metadata(path)?;
    ensure!(meta.is_file() && !linked(&meta), "Expected a regular file");
    ensure!(meta.len() <= spice::LIMIT as u64, "Model exceeds 256 KiB");
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let file = secure_open(path, false)?;
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let file = fs::File::open(path)?;
    ensure!(file.metadata()?.is_file(), "Expected a regular file");
    spice::Preview::read(
        path.file_name()
            .and_then(|s| s.to_str())
            .context("Invalid filename")?,
        file,
    )
}
fn check(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute()
            && path.as_os_str().len() <= 4096
            && path.components().count() <= 64
            && !path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir)),
        "Choose a bounded absolute path without '..'"
    );
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    for p in path.ancestors() {
        ensure!(!linked(&fs::symlink_metadata(p)?), "Skipped symbolic link");
    }
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn secure_open(path: &Path, directory: bool) -> Result<fs::File> {
    use rustix::fs::{Mode, OFlags, openat};
    let mut parent = fs::File::open("/")?;
    let mut parts = path.components().skip(1).peekable();
    while let Some(p) = parts.next() {
        let mut flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
        if directory || parts.peek().is_some() {
            flags |= OFlags::DIRECTORY;
        }
        parent = openat(&parent, p.as_os_str(), flags, Mode::empty())
            .context("Cannot open (links disabled)")?
            .into();
    }
    Ok(parent)
}

fn list(path: &Path, remaining: &mut usize) -> Result<Vec<PathBuf>> {
    check(path)?;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let names = {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        rustix::fs::Dir::new(secure_open(path, true)?)?.filter_map(|entry| match entry {
            Ok(e) if matches!(e.file_name().to_bytes(), b"." | b"..") => None,
            other => Some(other.map(|e| path.join(OsStr::from_bytes(e.file_name().to_bytes())))),
        })
    };
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let names = fs::read_dir(path)?.map(|e| e.map(|e| e.path()));
    let mut entries = vec![];
    for entry in names {
        ensure!(
            *remaining > 0,
            "Directory exceeds remaining entry budget (4096 total)"
        );
        *remaining -= 1;
        entries.push(entry?);
    }
    entries.sort();
    Ok(entries)
}

#[test]
fn vendor_scan_reviews_only_selected_bytes() {
    let temp = tempfile::tempdir().unwrap();
    let legacy = temp.path().join("vendor.lib");
    let modern = temp.path().join("other.lib");
    fs::write(&legacy, b"* \x80\r\n.model A D").unwrap();
    let utf8 = b"* \xc3\xa9\n.model B D";
    fs::write(&modern, utf8).unwrap();
    let libs = Libraries {
        folder: Some(temp.path().into()),
        installed: vec![legacy.clone(), modern],
        show: true,
    };
    let scan = Scan::default();
    let first = scan.run(&libs, Index::default()).unwrap();
    assert_eq!(first.entries.len(), 2);
    for entry in first.entries {
        assert!(entry.asset.contents.contains('é'));
        assert_eq!(spice::original_bytes(&entry.asset).unwrap(), utf8);
    }
    let approved = [(legacy.clone(), first.legacy[&legacy].sha256.clone())].into();
    let run = || {
        scan.run_confirmed(&libs, Index::default(), &approved)
            .unwrap()
    };
    let accepted = run();
    assert_eq!(accepted.entries.len(), 4);
    assert!(accepted.legacy.is_empty());
    fs::write(&legacy, b"* \x80 changed\r\n.model A D").unwrap();
    let stale = run();
    assert_eq!(stale.entries.len(), 2);
    assert!(
        stale
            .diagnostics
            .iter()
            .any(|n| n.contains("Source changed"))
    );
}
