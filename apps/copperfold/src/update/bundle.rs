//! Never call archive extract/unpack. Create regular files ourselves inside
//! a new private sibling. The inventory also bounds subsequent portable copies.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

const MAC: &str = "Copperfold.app/Contents/";
const RES: &str = "Copperfold.app/Contents/Resources/";
pub(super) const INDEX: &str = if cfg!(target_os = "macos") {
    "Copperfold.app/Contents/Resources/COPPERFOLD.json"
} else {
    "COPPERFOLD.json"
};
pub(super) const APP: &str = if cfg!(target_os = "macos") {
    "Copperfold.app/Contents/MacOS/copperfold"
} else if cfg!(windows) {
    "copperfold.exe"
} else {
    "copperfold"
};
const SOLVER: &str = if cfg!(target_os = "macos") {
    "Copperfold.app/Contents/MacOS/simulation/ngspice"
} else if cfg!(windows) {
    "simulation/ngspice.exe"
} else {
    "simulation/ngspice"
};
const LIMIT: u64 = 1024 * 1024 * 1024;
const COUNT: usize = 2048;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Inventory {
    version: String,
    target: String,
    files: BTreeMap<String, String>,
}

pub fn source() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let root = exe
        .ancestors()
        .nth(Path::new(APP).components().count())
        .context("Incomplete installation")?;
    ensure!(
        root.join(APP) == exe,
        "Keep the original Copperfold executable name"
    );
    Ok(root.to_owned())
}
pub fn packaged() -> bool {
    source().is_ok_and(|p| p.join(INDEX).is_file())
}
fn safe(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty()
            && name.len() <= 200
            && name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b" /-_.+".contains(&c)),
        "Invalid package path"
    );
    for s in name.split('/') {
        let base = s.split('.').next().unwrap().trim().to_ascii_uppercase();
        ensure!(
            !s.is_empty()
                && !s.ends_with(['.', ' '])
                && !s.starts_with(['.', ' '])
                && !matches!(base.as_str(), "CON" | "NUL" | "PRN" | "AUX")
                && !["COM", "LPT"].iter().any(|p| base
                    .strip_prefix(p)
                    .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())),
            "Unsafe package path {name}"
        );
    }
    Ok(())
}
fn executable(name: &str) -> bool {
    name == APP || name == SOLVER
}

fn regular(p: &Path) -> Result<fs::Metadata> {
    let m = fs::symlink_metadata(p)?;
    ensure!(m.is_file(), "Expected regular file {}", p.display());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(m.nlink() == 1, "Linked file {}", p.display());
    }
    Ok(m)
}
fn read_index(root: &Path, version: &str) -> Result<(Inventory, String)> {
    let path = root.join(INDEX);
    ensure!(
        regular(&path)?.len() < 512 * 1024,
        "Oversized package inventory"
    );
    let data = fs::read(path)?;
    let index: Inventory = serde_json::from_slice(&data)?;
    ensure!(
        index.target == TARGET && index.version == version && index.files.len() < COUNT,
        "Wrong package version or platform"
    );
    let mut names = BTreeSet::new();
    for name in index.files.keys() {
        safe(name)?;
        ensure!(
            name != INDEX && names.insert(name.to_ascii_lowercase()),
            "Duplicate inventory path"
        );
    }
    let resources = if cfg!(target_os = "macos") { RES } else { "" };
    let mut required = vec![APP.to_string(), SOLVER.to_string()];
    for name in [
        "BUILD.txt",
        "Third-party notices.txt",
        "Release notes.md",
        "LICENSE-APACHE",
        "LICENSE-MIT",
        "Copperfold for Altium users.md",
        "filter-expressions.md",
        "Generic Components.html",
        "Power IO/power_io.cfproj",
        "Generic RC/rc.cfproj",
        "Filter/Filter.cfproj",
        "Relay/Relay.cfproj",
    ] {
        required.push(format!("{resources}{name}"));
    }
    for name in [
        "COPYING",
        "README.txt",
        "build_ngspice.sh",
        "ngspice_47+ds.orig.tar.gz",
    ] {
        required.push(format!("{}/{name}", SOLVER.rsplit_once('/').unwrap().0));
    }
    if cfg!(target_os = "macos") {
        required.extend([format!("{MAC}Info.plist"), format!("{RES}Copperfold.icns")]);
        ensure!(
            index.files.keys().all(|n| n.starts_with(MAC)),
            "Expected self-contained app"
        );
    }
    for name in required {
        ensure!(
            index.files.contains_key(&name),
            "Incomplete package · missing {name}"
        );
    }
    Ok((index, digest(&data)))
}

fn walk(dir: &Path, prefix: &str, actual: &mut BTreeSet<String>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = format!(
            "{prefix}{}",
            entry.file_name().to_str().context("Unexpected file")?
        );
        safe(&name)?;
        ensure!(actual.len() < COUNT, "Too many files");
        if entry.file_type()?.is_dir() {
            let before = actual.len();
            walk(&entry.path(), &format!("{name}/"), actual)?;
            ensure!(before != actual.len(), "Unexpected empty directory");
        } else {
            regular(&entry.path())?;
            actual.insert(name);
        }
    }
    Ok(())
}

pub(super) fn verify(root: &Path, version: &str, strict: bool) -> Result<String> {
    let (mut index, id) = read_index(root, version)?;
    index.files.insert(INDEX.to_owned(), id.clone());
    if strict {
        let mut actual = BTreeSet::new();
        walk(root, "", &mut actual)?;
        ensure!(
            actual.iter().eq(index.files.keys()),
            "Additional or missing files · keep this version"
        );
    }
    let mut total = 0;
    for (name, hash) in &index.files {
        let p = root.join(name);
        if !strict
            && (name.starts_with(RES) || !name.starts_with(MAC))
            && name.contains('/')
            && !name.contains("simulation/")
            && !executable(name)
        {
            continue;
        }
        eda_engine::export::reject_links(p.parent().unwrap())?;
        let meta = regular(&p)?;
        total += meta.len();
        ensure!(
            total <= LIMIT && file_hash(&mut File::open(&p)?)? == *hash,
            "Modified file {name} · keep this version"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = meta.permissions().mode();
            ensure!(
                (mode & 0o111 != 0) == executable(name) && mode & 0o7000 == 0,
                "Unexpected permissions on {name}"
            );
        }
    }
    let build = fs::read_to_string(root.join(if cfg!(target_os = "macos") {
        format!("{RES}BUILD.txt")
    } else {
        "BUILD.txt".into()
    }))?;
    ensure!(
        build.lines().next() == Some(&format!("Copperfold {version}"))
            && build.lines().nth(1) == Some(&format!("Target {TARGET}"))
            && build.contains(&index.files[APP]),
        "Invalid build identity"
    );
    Ok(id)
}

pub(super) fn copy(source: &Path, dest: &Path, progress: &Progress) -> Result<String> {
    let (mut index, id) = read_index(source, VERSION)?;
    index.files.insert(INDEX.to_owned(), id.clone());
    let mut total = 0;
    for name in index.files.keys() {
        progress.active()?;
        let from = source.join(name);
        eda_engine::export::reject_links(from.parent().unwrap())?;
        total += regular(&from)?.len();
        ensure!(total <= LIMIT, "Portable copy too large");
        let to = dest.join(name);
        fs::create_dir_all(to.parent().unwrap())?;
        fs::copy(&from, &to)?;
        File::options().write(true).open(&to)?.sync_all()?;
        #[cfg(target_os = "macos")]
        if let Some(q) = xattr::get(&from, "com.apple.quarantine")? {
            xattr::set(&to, "com.apple.quarantine", &q)?
        }
    }
    #[cfg(target_os = "macos")]
    if let Some(q) = xattr::get(source.join("Copperfold.app"), "com.apple.quarantine")? {
        xattr::set(dest.join("Copperfold.app"), "com.apple.quarantine", &q)?;
    }
    ensure!(
        verify(dest, VERSION, true)? == id,
        "Portable source changed"
    );
    Ok(id)
}

#[derive(Default)]
struct Entries {
    count: usize,
    bytes: u64,
    names: BTreeMap<String, String>,
}
impl Entries {
    fn write(
        &mut self,
        root: &Path,
        name: &str,
        size: u64,
        dir: bool,
        mut input: impl Read,
    ) -> Result<()> {
        let name = if dir {
            name.strip_suffix('/').unwrap_or(name)
        } else {
            name
        };
        safe(name)?;
        self.count += 1;
        ensure!(
            self.count <= COUNT && size <= LIMIT - self.bytes && (!dir || size == 0),
            "Archive exceeds limits"
        );
        self.bytes += size;
        for path in Path::new(name)
            .ancestors()
            .filter_map(|p| p.to_str())
            .filter(|s| !s.is_empty())
        {
            let key = path.to_ascii_lowercase();
            if let Some(old) = self.names.insert(key, path.to_owned()) {
                ensure!(old == path && path != name, "Duplicate or colliding path");
            }
        }
        let p = root.join(name);
        if dir {
            fs::create_dir_all(p)?;
            return Ok(());
        }
        fs::create_dir_all(p.parent().unwrap())?;
        let mut file = File::create_new(&p)?;
        ensure!(
            std::io::copy(&mut input.by_ref().take(size + 1), &mut file)? == size,
            "Truncated package"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(if executable(name) {
                0o755
            } else {
                0o644
            }))?;
        }
        #[cfg(target_os = "macos")]
        if executable(name) {
            let q = format!("0081;{:x};Copperfold;{}", now(), uuid::Uuid::new_v4());
            xattr::set(&p, "com.apple.quarantine", q.as_bytes())?;
        }
        #[cfg(windows)]
        if executable(name) {
            fs::write(
                p.with_file_name(format!(
                    "{}:Zone.Identifier",
                    p.file_name().unwrap().to_string_lossy()
                )),
                b"[ZoneTransfer]\r\nZoneId=3\r\n",
            )?;
        }
        file.sync_all()?;
        Ok(())
    }
}
pub(super) fn unpack(
    mut file: File,
    root: &Path,
    version: &str,
    progress: &Progress,
) -> Result<String> {
    let mut entries = Entries::default();
    if cfg!(windows) {
        // Native Python packages use classic ZIP without a comment. Cap the
        // directory before letting the reader allocate its index.
        file.seek(std::io::SeekFrom::End(-22))?;
        let mut tail = [0u8; 22];
        file.read_exact(&mut tail)?;
        ensure!(
            &tail[..4] == b"PK\x05\x06"
                && u16::from_le_bytes([tail[10], tail[11]]) as usize <= COUNT
                && u32::from_le_bytes(tail[12..16].try_into()?) <= 1024 * 1024,
            "Unexpected ZIP directory"
        );
        file.rewind()?;
        let mut zip = zip::ZipArchive::new(file)?;
        ensure!(
            zip.len() <= COUNT && !zip.has_duplicate_names() && !zip.has_overlapping_entries()?,
            "Ambiguous ZIP"
        );
        zip.validate_header_consistency()?;
        for i in 0..zip.len() {
            progress.active()?;
            let mut item = zip.by_index(i)?;
            ensure!(
                item.is_file()
                    && item
                        .unix_mode()
                        .is_none_or(|m| matches!(m & 0o170000, 0 | 0o100000)),
                "Expected regular file"
            );
            let name = std::str::from_utf8(item.name_raw())?.to_owned();
            entries.write(root, &name, item.size(), false, &mut item)?;
        }
    } else {
        let decoder = flate2::read::GzDecoder::new(file);
        let mut tar = tar::Archive::new(decoder.take(LIMIT + 4 * 1024 * 1024));
        for item in tar.entries()?.raw(true) {
            progress.active()?;
            let item = item?;
            let ty = item.header().entry_type();
            ensure!(
                ty.is_file() || ty.is_dir(),
                "Expected files and directories only"
            );
            let name = String::from_utf8(item.path_bytes().into_owned())?;
            if ty.is_file() {
                let mode = item.header().mode()?;
                ensure!(
                    mode & 0o7000 == 0 && (mode & 0o111 != 0) == executable(&name),
                    "Unexpected executable permissions"
                );
            }
            entries.write(root, &name, item.size(), ty.is_dir(), item)?;
        }
        let mut rest = Vec::new();
        tar.into_inner().take(65537).read_to_end(&mut rest)?;
        ensure!(
            rest.len() <= 65536 && rest.iter().all(|b| *b == 0),
            "Unexpected trailing data"
        );
    }
    #[cfg(target_os = "macos")]
    {
        // The tarball also has convenient top-level copies for portable use.
        // Only the self-contained app belongs to the managed installation.
        for entry in fs::read_dir(root)? {
            let e = entry?;
            if e.file_name() != "Copperfold.app" {
                if e.file_type()?.is_dir() {
                    fs::remove_dir_all(e.path())?
                } else {
                    fs::remove_file(e.path())?
                }
            }
        }
        xattr::set(
            root.join("Copperfold.app"),
            "com.apple.quarantine",
            format!("0081;{:x};Copperfold;{}", now(), uuid::Uuid::new_v4()).as_bytes(),
        )?;
    }
    verify(root, version, true)
}

// Deliberately avoid recursive removal. Even a file added after inventory
// verification prevents its directory from being removed.
pub(super) fn remove_known(root: &Path, version: &str, identity: &str) -> Result<()> {
    let (mut index, id) = read_index(root, version)?;
    ensure!(id == identity, "Unknown retained files");
    index.files.insert(INDEX.into(), id);
    let mut directories = BTreeSet::new();
    for (name, hash) in index.files {
        let p = root.join(name);
        eda_engine::export::reject_links(p.parent().unwrap())?;
        regular(&p)?;
        ensure!(
            file_hash(&mut File::open(&p)?)? == hash,
            "Changed retained file"
        );
        fs::remove_file(&p)?;
        directories.extend(
            p.ancestors()
                .skip(1)
                .take_while(|d| d.starts_with(root))
                .map(Path::to_owned),
        );
    }
    for dir in directories.into_iter().rev() {
        fs::remove_dir(dir)?
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuse_reserved_paths_duplicates_collisions_and_overruns() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        for bad in [
            "",
            "/binary",
            "..",
            "../escape",
            "x/./y",
            "a\\b",
            "C:/bad",
            "bad:stream",
            "name.",
            "a//z",
            "prN.txt",
            "nul",
            "COM6",
            "LPT1.log",
            "bad\npath",
        ] {
            assert!(safe(bad).is_err(), "{bad}")
        }
        let mut entries = Entries::default();
        entries.write(tmp.path(), "File/doc", 1, false, &b"a"[..])?;
        for name in ["File/doc", "File/DOC", "file/second"] {
            assert!(
                entries
                    .write(tmp.path(), name, 1, false, &b"b"[..])
                    .is_err()
            );
        }
        assert!(
            entries
                .write(tmp.path(), "huge", LIMIT, false, std::io::empty())
                .is_err()
        );
        assert!(
            entries
                .write(tmp.path(), "short", 4, false, std::io::empty())
                .is_err()
        );
        assert_eq!(fs::read(tmp.path().join("File/doc"))?, b"a");
        Ok(())
    }
    #[cfg(unix)]
    #[test]
    fn refuse_links_and_devices_before_extracting() -> Result<()> {
        use flate2::{Compression, write::GzEncoder};
        use tar::{Builder, EntryType, Header};
        let tmp = tempfile::tempdir()?;
        for kind in [
            EntryType::Symlink,
            EntryType::Link,
            EntryType::Fifo,
            EntryType::Block,
        ] {
            let mut tar = Builder::new(GzEncoder::new(tempfile::tempfile()?, Compression::fast()));
            let mut header = Header::new_ustar();
            header.set_path("intruder")?;
            header.set_entry_type(kind);
            header.set_size(0);
            header.set_mode(0o644);
            header.set_link_name("../outside")?;
            header.set_cksum();
            tar.append(&header, std::io::empty())?;
            let mut file = tar.into_inner()?.finish()?;
            file.rewind()?;
            assert!(
                unpack(file, tmp.path(), "1.0.0", &Progress::default())
                    .unwrap_err()
                    .to_string()
                    .contains("Expected files")
            );
            assert_eq!(fs::read_dir(tmp.path())?.count(), 0);
        }
        Ok(())
    }
    #[test]
    fn inventory_walk_preserves_extras_and_rejects_empty_directories() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        fs::write(tmp.path().join("My project.cfproj"), b"draft")?;
        let mut names = BTreeSet::new();
        walk(tmp.path(), "", &mut names)?;
        assert!(names.contains("My project.cfproj"));
        fs::create_dir(tmp.path().join("Extra"))?;
        assert!(walk(tmp.path(), "", &mut BTreeSet::new()).is_err());
        assert_eq!(fs::read(tmp.path().join("My project.cfproj"))?, b"draft");
        Ok(())
    }
}
