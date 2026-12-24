//! Keep the reviewed inode and parent open through both publication and
//! retirement. An interrupted operation leaves human-readable repair paths.
use super::{attachments::key, valid_stem};
use anyhow::{Context, Result, ensure};
use same_file::Handle;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub fn sync(path: &Path) -> Result<()> {
    #[cfg(unix)]
    fs::File::open(path.parent().context("Missing directory")?)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[derive(Clone)]
pub struct Source {
    path: PathBuf,
    parent: std::sync::Arc<Handle>,
    identity: std::sync::Arc<Handle>,
    bytes: std::sync::Arc<Vec<u8>>,
}
impl Source {
    pub fn read(path: &Path) -> Result<Self> {
        let dir = path.parent().context("Missing directory")?;
        super::attachments::ordinary(path)?;
        ensure!(
            path.symlink_metadata()?.is_file()
                && !path.metadata()?.permissions().readonly()
                && !dir.metadata()?.permissions().readonly(),
            "Rename requires a writable regular file and folder · {}",
            path.display()
        );
        let source = Self {
            path: path.into(),
            parent: Handle::from_path(dir)?.into(),
            identity: Handle::from_path(path)?.into(),
            bytes: fs::read(path)?.into(),
        };
        source.verify(path)?;
        Ok(source)
    }
    pub fn verify(&self, path: &Path) -> Result<()> {
        crate::export::reject_links(path.parent().unwrap())?;
        ensure!(!path.is_symlink(), "Linked path");
        ensure!(
            Handle::from_path(path.parent().unwrap())? == *self.parent
                && Handle::from_path(path)? == *self.identity
                && fs::read(path)? == *self.bytes,
            "File or directory changed · {}",
            path.display()
        );
        Ok(())
    }
    pub fn plan(self, stem: &str) -> Result<Move> {
        self.plan_member(stem, None)
    }
    pub(super) fn plan_member(self, stem: &str, member_owner: Option<&Path>) -> Result<Move> {
        super::attachments::check_claims(&self.path, member_owner)?;
        let ext = self
            .path
            .extension()
            .and_then(|s| s.to_str())
            .context("Missing extension")?;
        ensure!(
            valid_stem(stem)
                && eda_format::native::suffix(stem).is_none()
                && !key(stem).ends_with(&format!(".{}", key(ext))),
            "Enter a portable filename without its extension"
        );
        let new = self.path.with_file_name(format!("{stem}.{ext}"));
        let old = &self.path;
        ensure!(new != *old, "Unchanged name");
        for entry in fs::read_dir(new.parent().unwrap())? {
            let p = entry?.path();
            ensure!(
                p == *old || key(&p.to_string_lossy()) != key(&new.to_string_lossy()),
                "A file with this name already exists · {}",
                p.display()
            );
        }
        let alias = new.try_exists()?;
        if alias {
            ensure!(
                old.to_string_lossy()
                    .eq_ignore_ascii_case(&new.to_string_lossy()),
                "Path already exists"
            );
            self.verify(&new)?;
        } else if key(&new.to_string_lossy()) != key(&old.to_string_lossy()) {
            super::attachments::check_destination(&new, true)?;
        }
        self.verify(old)?;
        Ok(Move {
            source: self,
            new,
            alias,
            member_owner: member_owner.map(Path::to_owned),
        })
    }
}
pub struct Move {
    source: Source,
    new: PathBuf,
    alias: bool,
    member_owner: Option<PathBuf>,
}
impl Move {
    pub fn old(&self) -> &Path {
        &self.source.path
    }
    pub fn new_path(&self) -> &Path {
        &self.new
    }
    pub fn verify(&self) -> Result<()> {
        self.source.verify(self.old())?;
        self.source.verify(&self.new)
    }
    pub fn publish(&self) -> Result<()> {
        super::attachments::ordinary(self.old())?;
        self.source.verify(self.old())?;
        if self.alias {
            self.source.verify(&self.new)?;
            fs::rename(self.old(), &self.new)?;
        } else {
            fs::hard_link(self.old(), &self.new)?;
        }
        Ok(())
    }
    pub fn durable(&self) -> Result<()> {
        self.verify()?;
        sync(&self.new)
    }
    pub fn retire(&self, rollback: bool) -> Result<()> {
        let retired = if rollback { &self.new } else { self.old() };
        super::attachments::check_claims(retired, self.member_owner.as_deref())?;
        self.verify()?;
        if self.alias {
            if rollback {
                fs::rename(&self.new, self.old())?;
            }
        } else {
            fs::remove_file(if rollback { &self.new } else { self.old() })?;
        }
        self.source
            .verify(if rollback { self.old() } else { &self.new })?;
        sync(&self.new)
    }
}

pub fn check_intent(project: &Path) -> Result<()> {
    check_folder(project.parent().context("Missing project folder")?)
}
pub fn check_folder(dir: &Path) -> Result<()> {
    check_marker(&dir.join(".eda/rename.intent"))
}
pub fn check_group(group: &Path) -> Result<()> {
    check_marker(&group.with_file_name(".eda/group-rename.intent"))
}
fn check_marker(path: &Path) -> Result<()> {
    if path.try_exists()? {
        anyhow::bail!(
            "Interrupted rename · {}. Back up both paths, verify the manifest, setup and group references, restore the matching files, then remove {} and reopen.",
            if path.symlink_metadata()?.is_file() && path.metadata()?.len() < 65536 {
                fs::read_to_string(path).unwrap_or_default()
            } else {
                String::new()
            },
            path.display()
        )
    }
    Ok(())
}
pub fn intent(project: &Path, details: &str) -> Result<Source> {
    let group = project
        .extension()
        .is_some_and(|ext| eda_format::native::GROUP.matches(ext));
    let p = project.with_file_name(if group {
        ".eda/group-rename.intent"
    } else {
        ".eda/rename.intent"
    });
    check_marker(&p)?;
    fs::create_dir_all(p.parent().unwrap())?;
    crate::export::reject_links(p.parent().unwrap())?;
    let mut f = fs::File::create_new(&p)?;
    f.write_all(details.as_bytes())?;
    f.sync_all()?;
    // Keep a shared reader across closure of the writer. Windows'
    // link-count check requires the writable handle to be closed.
    let held = Handle::from_path(&p)?;
    ensure!(held == Handle::from_file(f)?, "Rename marker replaced");
    sync(&p)?;
    reviewed_marker(&p, held, details)
}
fn reviewed_marker(path: &Path, held: Handle, details: &str) -> Result<Source> {
    let source = Source::read(path)?;
    ensure!(
        *source.identity == held && source.bytes.as_slice() == details.as_bytes(),
        "Rename marker replaced"
    );
    Ok(source)
}
impl Source {
    pub fn clear(self) -> Result<()> {
        self.verify(&self.path)?;
        fs::remove_file(&self.path)?;
        sync(&self.path)
    }
}

#[test]
fn recovery_marker_cannot_adopt_a_replacement_or_edited_details() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("rename.intent");
    fs::write(&path, "reviewed")?;
    let held = Handle::from_path(&path)?;
    fs::rename(&path, dir.path().join("original"))?;
    fs::write(&path, "reviewed")?;
    assert!(reviewed_marker(&path, held, "reviewed").is_err());
    let held = Handle::from_path(&path)?;
    fs::write(&path, "edited")?;
    assert!(reviewed_marker(&path, held, "reviewed").is_err());
    assert_eq!(fs::read_to_string(&path)?, "edited");
    Ok(())
}
