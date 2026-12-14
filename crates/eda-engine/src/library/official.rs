//! Install only the supported records of the official CC0 Base snapshot.
use anyhow::{Context, Result, ensure};
use directories::ProjectDirs;
use eda_model::Id;
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

const REVISION: &str = "dc037a238eb5efcc034dd9d62e5775d5c21e90e4";
// Hash of sorted "relative path<TAB>file SHA-256<LF>" entries. This pins the
// selected library bytes independently of GitHub's tar/gzip compression.
const CONTENT_HASH: &str = "b700c0132da9c757b9f54930dc686c33ea086ed52ab323cfa1389e5541b08aeb";

pub(super) fn base() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("org", "eda2", "eda2").context("no user cache directory")?;
    let parent = dirs.cache_dir().join("librepcb");
    let cached = parent.join(format!("{REVISION}-step"));
    if cached.is_dir() {
        return Ok(cached);
    }
    fs::create_dir_all(&parent)?;
    let stage = tempfile::tempdir_in(&parent)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into();
    let url = format!(
        "https://codeload.github.com/LibrePCB-Libraries/LibrePCB_Base.lplib/tar.gz/{REVISION}"
    );
    let response = agent
        .get(&url)
        .call()
        .context("downloading official LibrePCB Base")?;
    let compressed = response.into_body().into_reader().take(32 * 1024 * 1024);
    extract(
        GzDecoder::new(compressed).take(160 * 1024 * 1024),
        stage.path(),
    )?;
    if let Err(error) = fs::rename(stage.path(), &cached)
        && !cached.is_dir()
    {
        return Err(error).context("publishing LibrePCB Base cache");
    }
    Ok(cached)
}

fn extract(reader: impl Read, target: &Path) -> Result<()> {
    let mut archive = tar::Archive::new(reader);
    let mut hashes = BTreeMap::new();
    let prefix = format!("LibrePCB_Base.lplib-{REVISION}/");
    for entry in archive.entries()? {
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let bytes = entry.path_bytes();
        let Some(path) = std::str::from_utf8(&bytes)?.strip_prefix(&prefix) else {
            continue;
        };
        if !included(path) {
            continue;
        }
        let path = path.to_owned();
        ensure!(
            entry.size() <= 8 * 1024 * 1024,
            "oversized record in official library"
        );
        let mut data = Vec::new();
        entry.read_to_end(&mut data)?;
        ensure!(
            hashes.insert(path.clone(), Sha256::digest(&data)).is_none(),
            "duplicate library record"
        );
        let dest = target.join(&path);
        fs::create_dir_all(dest.parent().context("missing record directory")?)?;
        fs::write(dest, data)?;
    }
    let mut digest = Sha256::new();
    for (path, hash) in hashes {
        digest.update(format!("{path}\t{hash:x}\n"));
    }
    ensure!(
        format!("{:x}", digest.finalize()) == CONTENT_HASH,
        "official library contents failed verification"
    );
    Ok(())
}

pub(super) fn included(path: &str) -> bool {
    match path.split('/').collect::<Vec<_>>().as_slice() {
        [".librepcb-lib" | "library.lp" | "LICENSE.txt"] => true,
        ["pkg", id, file]
            if id.parse::<Id>().is_ok()
                && file
                    .strip_suffix(".step")
                    .is_some_and(|stem| stem.parse::<Id>().is_ok()) =>
        {
            true
        }
        [kind, id, name] if id.parse::<Id>().is_ok() => matches!(
            (*kind, *name),
            ("dev", "device.lp" | ".librepcb-dev")
                | ("cmp", "component.lp" | ".librepcb-cmp")
                | ("sym", "symbol.lp" | ".librepcb-sym")
                | ("pkg", "package.lp" | ".librepcb-pkg")
        ),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive_paths_are_limited_to_library_data() {
        assert!(included("LICENSE.txt"));
        assert!(included(
            "pkg/a30db46d-fbc1-410c-950a-d1354cef9aa1/72e4a9fb-9fdb-42ae-9221-03a13ad990f6.step"
        ));
        assert!(included(
            "dev/a30db46d-fbc1-410c-950a-d1354cef9aa1/device.lp"
        ));
        for path in [
            "../LICENSE.txt",
            "/library.lp",
            "pkg/../package.lp",
            "C:\\library.lp",
            ".git/config",
            "pkg/a30db46d-fbc1-410c-950a-d1354cef9aa1/model.step",
        ] {
            assert!(!included(path));
        }
        assert!(extract(std::io::empty(), tempfile::tempdir().unwrap().path()).is_err());
    }
}
