use super::*;
use std::path::Component;
use unicode_normalization::UnicodeNormalization;
fn folded(s: &str) -> String {
    s.to_uppercase().nfc().collect()
}

/// Compare canonical output and dependency paths using the same portable
/// component spelling as the publication-time availability check.
pub fn overlaps(a: &Path, b: &Path) -> bool {
    let normalize = |path: &Path| PathBuf::from(folded(&path.to_string_lossy()));
    let (a, b) = (normalize(a), normalize(b));
    a.starts_with(&b) || b.starts_with(a)
}

fn segment(s: &str) -> Result<()> {
    let base = s.split('.').next().unwrap().trim_end().to_uppercase();
    let port = (base.starts_with("COM") || base.starts_with("LPT"))
        && base.chars().count() == 4
        && "0123456789¹²³".contains(base.chars().last().unwrap());
    ensure!(
        !s.is_empty()
            && s.trim() == s
            && !s.ends_with('.')
            && s.len() <= 255
            && !s.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*', '~'])
            && !s.chars().any(char::is_control)
            && !matches!(
                base.as_str(),
                "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$"
            )
            && !port,
        "Invalid portable path component {s:?}"
    );
    Ok(())
}
pub fn check_names(files: &[String]) -> Result<()> {
    let mut seen = BTreeMap::new();
    for name in files {
        let mut prefix = String::new();
        for part in name.split('/') {
            segment(part)?;
            if !prefix.is_empty() {
                prefix.push('/')
            }
            prefix.push_str(part);
            let file = prefix == *name;
            if let Some((previous, is_file)) = seen.insert(folded(&prefix), (prefix.clone(), file))
            {
                ensure!(
                    previous == prefix && !file && !is_file,
                    "Duplicate or conflicting path {name}"
                );
            }
        }
    }
    Ok(())
}
pub(crate) fn check_copies(files: &[String]) -> Result<()> {
    check_names(files)?;
    for n in files {
        ensure!(
            n.split('/').all(|s| !s.starts_with('.')
                && !matches!(
                    s.to_lowercase().as_str(),
                    "outputs" | "releases" | "output_manifest.json" | "release.json"
                )),
            "Exclude metadata and outputs from Copy Files · {n}"
        );
    }
    Ok(())
}
pub(super) fn read(root: &Path, name: &str, copy: bool) -> Result<Vec<u8>> {
    let path = root.join(name);
    export::reject_links(path.parent().unwrap())?;
    if copy {
        for p in path.ancestors().skip(1).take_while(|p| *p != root) {
            ensure!(
                !p.join("output_manifest.json").try_exists()?
                    && !p.join("release.json").try_exists()?,
                "Choose a project file outside generated trees · {name}"
            );
        }
    }
    let m = fs::symlink_metadata(&path).with_context(|| format!("Missing project file {name}"))?;
    ensure!(m.is_file(), "Expected regular file · {name}");
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(m.file_attributes() & 0x400 == 0, "Reparse point · {name}");
    }
    if copy {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            ensure!(m.nlink() == 1, "Choose a file without hard links · {name}");
        }
    }
    Ok(fs::read(path)?)
}
pub fn available(path: &Path) -> Result<()> {
    export::reject_links(path)?;
    ensure!(
        !path.try_exists()?,
        "Destination already exists · choose a new name"
    );
    if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
        let name = path.file_name().context("Missing name")?.to_string_lossy();
        for ent in fs::read_dir(parent)? {
            ensure!(
                folded(&ent?.file_name().to_string_lossy()) != folded(&name),
                "Destination already exists · choose a new name"
            );
        }
    }
    Ok(())
}
/// A release owns the complete tree below its inventory. A new subfolder
/// would invalidate an earlier receipt, even if the new name is unused.
pub(super) fn available_release(path: &Path) -> Result<()> {
    available(path)?;
    for dir in path.ancestors().skip(1) {
        match fs::symlink_metadata(dir.join("release.json")) {
            Ok(_) => anyhow::bail!(
                "Choose a destination outside the existing release at {}",
                dir.display()
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
pub fn destination(s: &ProjectState, c: &Config) -> Result<PathBuf> {
    let text = c.destination.to_str().context("Invalid release path")?;
    if text.contains("[ProjectName]") {
        segment(&s.manifest.name)?
    }
    let name = text.replace("[ProjectName]", &s.manifest.name);
    let path = PathBuf::from(&name);
    ensure!(
        !name
            .split(std::path::is_separator)
            .any(|part| matches!(part, "." | "..")),
        "Choose a destination without traversal"
    );
    #[cfg(windows)]
    ensure!(!name.starts_with(['/', '\\']), "Choose a local drive");
    ensure!(
        path.is_absolute()
            && path.file_name().is_some()
            && !name.contains(['[', ']'])
            && !name.ends_with(['/', '\\']),
        "Choose an absolute destination with a resolved name"
    );
    for part in path.components() {
        match part {
            Component::Normal(n) => {
                let n = n.to_str().unwrap();
                segment(n)?;
                ensure!(
                    !matches!(n.to_lowercase().as_str(), ".git" | ".eda"),
                    "Choose a directory outside project metadata"
                );
            }
            Component::RootDir | Component::Prefix(_) => (),
            _ => anyhow::bail!("Choose a destination without traversal"),
        }
    }
    ensure!(
        !c.zip || name.to_lowercase().ends_with(".zip"),
        "Enter a .zip archive name"
    );
    Ok(path)
}
pub fn child(s: &ProjectState, template: &str, v: Option<Id>) -> Result<String> {
    let variant = match v {
        Some(id) => s
            .manifest
            .variants
            .get(&id)
            .context("Missing variant")?
            .name
            .as_str(),
        None => "Base",
    };
    if template.contains("[VariantName]") {
        segment(variant)?
    }
    if template.contains("[ProjectName]") {
        segment(&s.manifest.name)?
    }
    let result = template
        .replace("[ProjectName]", &s.manifest.name)
        .replace("[VariantName]", variant);
    ensure!(!result.contains(['[', ']']), "Unknown token in {template}");
    for part in result.split('/') {
        segment(part)?
    }
    Ok(result)
}

/// Pin the closest existing parent across the review. A missing child must
/// still be missing when this release starts creating its own directories.
pub(super) struct Anchor {
    directory: PathBuf,
    pub(super) handle: same_file::Handle,
}
impl Anchor {
    pub fn new(dest: &Path) -> Result<Self> {
        let directory = dest
            .ancestors()
            .skip(1)
            .find(|p| p.is_dir())
            .context("Missing destination root")?
            .to_owned();
        Ok(Self {
            handle: same_file::Handle::from_path(&directory)?,
            directory,
        })
    }
    pub fn verify(&self, dest: &Path) -> Result<()> {
        available_release(dest)?;
        let current = Self::new(dest)?;
        ensure!(
            self.directory == current.directory && self.handle == current.handle,
            "Destination folder changed · prepare again"
        );
        Ok(())
    }
    pub fn create_parents(&mut self, dest: &Path) -> Result<()> {
        self.verify(dest)?;
        let parent = dest.parent().unwrap();
        for p in parent
            .strip_prefix(&self.directory)?
            .to_owned()
            .components()
        {
            self.directory.push(p);
            fs::create_dir(&self.directory)?;
            export::reject_links(&self.directory)?;
            self.handle = same_file::Handle::from_path(&self.directory)?;
        }
        Ok(())
    }
}

pub(super) fn verify_tree(dir: &Path, files: &Tree) -> Result<()> {
    let mut expected = BTreeSet::new();
    for (n, bytes) in files {
        let path = dir.join(n);
        expected.extend(
            path.ancestors()
                .take_while(|p| *p != dir)
                .map(Path::to_owned),
        );
        ensure!(
            &read(dir, n, false)? == bytes,
            "Publication bytes changed · {n}"
        );
    }
    let mut stack = vec![dir.to_owned()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            ensure!(expected.remove(&entry.path()), "Unexpected file in release");
            if entry.file_type()?.is_dir() {
                stack.push(entry.path())
            } else {
                ensure!(entry.file_type()?.is_file(), "Unexpected link in release")
            }
        }
    }
    ensure!(expected.is_empty(), "Missing files in release");
    Ok(())
}
