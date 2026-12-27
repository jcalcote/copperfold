//! Signed desktop updates. No transport is started from process dispatch.
mod bundle;
pub mod feed;
mod install;
mod register;
use anyhow::{Context, Result, bail, ensure};
pub use bundle::packaged;
pub use install::{
    Info, Ready, Restart, acknowledge, dismiss_recovery, dispatch, finish, info, prepare, remove,
    rollback, stable_path, take_attempt,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

pub const TARGET: &str = env!("COPPERFOLD_TARGET");
#[cfg(not(update_fixture))]
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
#[cfg(update_fixture)]
pub const VERSION: &str = env!("COPPERFOLD_TEST_VERSION");
#[cfg(all(update_fixture, not(debug_assertions)))]
compile_error!("Fixture support is never permitted in optimized distribution builds.");

#[derive(Default)]
pub struct Progress {
    pub cancel: AtomicBool,
    pub bytes: AtomicU64,
}
impl Progress {
    fn active(&self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Relaxed), "Cancelled");
        Ok(())
    }
}
fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn file_hash(file: &mut File) -> Result<String> {
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = vec![0u8; 128 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    use std::fmt::Write as _;
    let mut hex = String::with_capacity(64);
    for byte in hash.finish().as_ref() {
        write!(hex, "{byte:02x}")?;
    }
    Ok(hex)
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn root() -> Result<PathBuf> {
    let dirs = directories::ProjectDirs::from("org", "Copperfold", "Copperfold")
        .context("No user data directory")?;
    let path = dirs.data_local_dir().join("installation");
    ensure!(path.is_absolute(), "Expected an absolute installation path");
    Ok(path)
}
fn private() -> Result<PathBuf> {
    let path = root()?;
    eda_engine::export::reject_links(&path)?;
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(&path)?;
    Ok(path)
}
fn lock(path: &Path) -> Result<File> {
    ensure!(!path.is_symlink(), "Invalid lock path");
    let f = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    Ok(f)
}
fn exclusive(path: &Path) -> Result<File> {
    let f = lock(path)?;
    f.try_lock()
        .context("Another update is in progress. Retry later.")?;
    Ok(f)
}
fn read<T: serde::de::DeserializeOwned + Default>(path: &Path) -> Result<T> {
    ensure!(!path.is_symlink(), "Invalid settings path");
    match fs::read(path) {
        Ok(data) => Ok(serde_json::from_slice(&data)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e.into()),
    }
}
fn write(path: &Path, value: &impl Serialize) -> Result<()> {
    let parent = path.parent().unwrap();
    let mut out = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut out, value)?;
    out.as_file().sync_all()?;
    out.persist(path)?;
    #[cfg(unix)]
    File::open(parent)?.sync_all()?;
    Ok(())
}
#[derive(Serialize, Deserialize, Debug, Default, Copy, Clone, PartialEq, Eq)]
pub enum Frequency {
    Never,
    #[default]
    Startup,
    Day,
    ThreeDays,
    Week,
    TwoWeeks,
    Month,
}
impl Frequency {
    pub const ALL: [Self; 7] = [
        Self::Never,
        Self::Startup,
        Self::Day,
        Self::ThreeDays,
        Self::Week,
        Self::TwoWeeks,
        Self::Month,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Never => "Never",
            Self::Startup => "On Start-up",
            Self::Day => "Every day",
            Self::ThreeDays => "Every 3 days",
            Self::Week => "Every week",
            Self::TwoWeeks => "Every 2 weeks",
            Self::Month => "Every month",
        }
    }
    fn due(self, then: u64, now: u64) -> bool {
        let days = match self {
            Self::Never => return false,
            Self::Startup => return true,
            Self::Day => 1,
            Self::ThreeDays => 3,
            Self::Week => 7,
            Self::TwoWeeks => 14,
            Self::Month => 30,
        };
        then == 0 || now < then || now - then >= days * 86400
    }
    pub fn scheduled(self) -> bool {
        self.due(
            root()
                .and_then(|p| read(&p.join("checked")))
                .unwrap_or_default(),
            now(),
        )
    }
}
pub fn checked() {
    if let Ok(p) = private() {
        let _ = write(&p.join("checked"), &now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_interval_and_clock_reset() {
        for (frequency, days) in Frequency::ALL.into_iter().zip([0, 0, 1, 3, 7, 14, 30]) {
            assert!(!Frequency::Never.due(12, 11));
            assert!(Frequency::Startup.due(12, 12));
            if days == 0 {
                continue;
            }
            let due = 100 + days * 86400;
            assert!(frequency.due(0, 0));
            assert!(frequency.due(100, 1));
            assert!(frequency.due(100, due));
            assert!(!frequency.due(100, due - 1));
        }
    }
}
