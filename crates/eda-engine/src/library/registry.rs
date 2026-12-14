//! Install the same versioned library set published to LibrePCB's Library Manager.
//! Readers see the previous complete catalog until every new archive is verified.
use super::{official::included, sexpr::Node};
use anyhow::{Context, Result, ensure};
use directories::ProjectDirs;
use eda_model::Id;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

const INDEX: &str = "https://api.librepcb.org/api/v1/libraries/v2";
const MIB: u64 = 1024 * 1024;

#[derive(Deserialize)]
struct Page {
    results: Vec<Library>,
    next: Option<String>,
}
#[derive(Deserialize, Serialize)]
struct Library {
    uuid: Id,
    download_url: String,
    download_size: u64,
    download_sha256: String,
    dependencies: Vec<Id>,
}

fn validate(libs: &[Library]) -> Result<()> {
    ensure!(!libs.is_empty(), "LibrePCB returned an empty library index");
    let ids: HashSet<_> = libs.iter().map(|l| l.uuid).collect();
    ensure!(
        ids.len() == libs.len(),
        "duplicate library in official index"
    );
    for l in libs {
        ensure!(
            l.download_sha256.len() == 64
                && l.download_sha256.bytes().all(|b| b.is_ascii_hexdigit()),
            "missing or invalid archive digest for {}",
            l.uuid
        );
        ensure!(
            l.download_url.starts_with("https://") && (1..=512 * MIB).contains(&l.download_size),
            "invalid download for {}",
            l.uuid
        );
        ensure!(
            l.dependencies.iter().all(|id| ids.contains(id)),
            "missing official dependency for {}",
            l.uuid
        );
    }
    Ok(())
}

fn unpack(bytes: &[u8], target: &Path, library: &Library) -> Result<()> {
    ensure!(
        bytes.len() as u64 == library.download_size
            && format!("{:x}", Sha256::digest(bytes))
                .eq_ignore_ascii_case(&library.download_sha256),
        "archive size or SHA-256 mismatch"
    );
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut total = 0;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i)?;
        let name = file.name()?;
        let Some((_, relative)) = name.split_once('/') else {
            continue;
        };
        if !included(relative) {
            continue;
        }
        let size = file.size();
        ensure!(size <= 8 * MIB, "oversized library record");
        total += size;
        ensure!(total <= 512 * MIB, "oversized library");
        let dest = target.join(relative);
        fs::create_dir_all(dest.parent().context("missing record directory")?)?;
        let mut out = fs::File::create_new(dest)?;
        let n = std::io::copy(&mut file.by_ref().take(size + 1), &mut out)?;
        ensure!(n == size, "invalid record size");
    }
    let descriptor = Node::parse(&fs::read_to_string(target.join("library.lp"))?)?;
    ensure!(
        descriptor.atom(0)? == "librepcb_library"
            && descriptor.atom(1)?.parse::<Id>()? == library.uuid,
        "unexpected library identity"
    );
    ensure!(
        fs::read_to_string(target.join(".librepcb-lib"))?.trim() == "2",
        "unsupported official library format"
    );
    // Keep the original download too, including models the native editor cannot represent.
    fs::write(target.join("upstream.zip"), bytes)?;
    Ok(())
}

pub(super) fn roots(refresh: bool) -> Result<Vec<PathBuf>> {
    let cache = ProjectDirs::from("org", "eda2", "eda2")
        .context("missing cache directory")?
        .cache_dir()
        .join("librepcb/registry-v2-step");
    fs::create_dir_all(&cache)?;
    let manifest = cache.join("active.json");
    if !refresh && manifest.try_exists()? {
        let libs: Vec<Library> = serde_json::from_slice(&fs::read(&manifest)?)?;
        validate(&libs)?;
        let roots: Vec<_> = libs
            .iter()
            .map(|l| cache.join(&l.download_sha256))
            .collect();
        if roots.iter().all(|r| r.join(".librepcb-lib").is_file()) {
            return Ok(roots);
        }
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into();
    let mut next = Some(INDEX.to_owned());
    let mut seen = HashSet::new();
    let mut libs = Vec::new();
    while let Some(url) = next {
        ensure!(
            (url == INDEX || url.starts_with(&format!("{INDEX}?"))) && seen.insert(url.clone()),
            "unexpected LibrePCB index page"
        );
        let page: Page = serde_json::from_slice(
            &agent
                .get(&url)
                .call()?
                .body_mut()
                .with_config()
                .limit(8 * MIB)
                .read_to_vec()?,
        )?;
        libs.extend(page.results);
        next = page.next;
    }
    validate(&libs)?;
    let mut roots = Vec::with_capacity(libs.len());
    for lib in &libs {
        let dest = cache.join(&lib.download_sha256);
        if !dest.is_dir() {
            let stage = tempfile::tempdir_in(&cache)?;
            let bytes = agent
                .get(&lib.download_url)
                .call()
                .with_context(|| format!("downloading {}", lib.download_url))?
                .body_mut()
                .with_config()
                .limit(lib.download_size + 1)
                .read_to_vec()?;
            unpack(&bytes, stage.path(), lib)
                .with_context(|| format!("installing {}", lib.download_url))?;
            if let Err(e) = fs::rename(stage.path(), &dest)
                && !dest.is_dir()
            {
                return Err(e.into());
            }
        }
        roots.push(dest);
    }
    let mut staged = tempfile::NamedTempFile::new_in(&cache)?;
    serde_json::to_writer(staged.as_file_mut(), &libs)?;
    staged.flush()?;
    staged.persist(manifest)?;
    Ok(roots)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_checks_archive_bytes_identity_and_dependency_closure() {
        let id: Id = "bf53c081-4cf1-4936-91f6-b736c8dfbccf".parse().unwrap();
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in [
            ("source/.librepcb-lib", "2".to_string()),
            ("source/library.lp", format!("(librepcb_library {id})")),
            ("source/package.step", "model".to_string()),
        ] {
            writer
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(data.as_bytes()).unwrap();
        }
        let bytes = writer.finish().unwrap().into_inner();
        let mut lib = Library {
            uuid: id,
            download_url: "https://example.org/library.zip".into(),
            download_size: bytes.len() as u64,
            download_sha256: format!("{:x}", Sha256::digest(&bytes)),
            dependencies: vec![],
        };
        validate(std::slice::from_ref(&lib)).unwrap();
        let out = tempfile::tempdir().unwrap();
        unpack(&bytes, out.path(), &lib).unwrap();
        assert_eq!(fs::read(out.path().join("upstream.zip")).unwrap(), bytes);
        assert!(!out.path().join("package.step").exists());
        let other: Id = "5c2033f5-6a12-4032-842b-55d14257f5ba".parse().unwrap();
        lib.dependencies.push(other);
        assert!(validate(std::slice::from_ref(&lib)).is_err());
        lib.uuid = other;
        assert!(unpack(&bytes, tempfile::tempdir().unwrap().path(), &lib).is_err());
        lib.download_sha256 = "0".repeat(64);
        assert!(unpack(&bytes, tempfile::tempdir().unwrap().path(), &lib).is_err());
    }
}
