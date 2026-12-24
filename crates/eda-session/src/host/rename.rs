use super::*;
use crate::lease::Lease;
use anyhow::{Context, Result, ensure};
use eda_engine::commands::rename::{Source, intent};
use eda_format::native::{SIMULATION, default_setup};
use std::fs;

#[derive(Clone)]
pub struct Reviewed {
    manifest: Source,
    setup: Option<Source>,
}
impl Reviewed {
    pub fn read(path: &Path) -> Result<Self> {
        eda_format::recovery::safe(path)?;
        let canonical = path.canonicalize()?;
        let path = canonical.as_path();
        let setup = default_setup(path)?;
        Ok(Self {
            manifest: Source::read(path)?,
            setup: setup
                .try_exists()?
                .then(|| Source::read(&setup))
                .transpose()?,
        })
    }
}

fn name(p: &Path) -> Result<&str> {
    p.file_name()
        .and_then(|n| n.to_str())
        .context("Invalid filename")
}
impl Host {
    pub fn rename_project(
        &mut self,
        expected: ProjectRevision,
        reviewed: Reviewed,
        stem: &str,
        group: Option<&Path>,
        update: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<Option<String>> {
        let engine = self.engine.lock().unwrap();
        let mut owner = self.owner.lock().unwrap();
        let path = &self.record.manifest_path;
        let saved = engine.saved_snapshot();
        ensure!(
            self.accepting.load(Ordering::Acquire) && expected == engine.revision(),
            "Project changed · reopen Rename"
        );
        self.check_close(&[]).map_err(anyhow::Error::msg)?;
        ensure!(
            !eda_engine::commands::attachments::pending(path),
            "Recover interrupted membership change first"
        );
        owner.verify()?;
        ensure!(
            !self.disk.incomplete(path, saved) && self.disk.current(path, saved),
            "Project files changed"
        );
        let project = reviewed.manifest.plan(stem)?;
        let target = project.new_path();
        let repo = vcs::Repo::new(path);
        repo.check_lineage(saved)?;
        let check = |a: &Path, b: &Path| -> Result<()> {
            engine.check_rename_dependencies(name(a)?, name(b)?)?;
            repo.check_rename(name(a)?, name(b)?)
        };
        check(path, target)?;
        let old_setup = default_setup(path)?;
        let new_setup = target.with_extension(old_setup.extension().unwrap());
        ensure!(
            old_setup.try_exists()? == reviewed.setup.is_some() && !old_setup.is_symlink(),
            "Default simulation setup changed"
        );
        let setup = reviewed.setup.map(|s| s.plan(stem)).transpose()?;
        if setup.is_some() {
            check(&old_setup, &new_setup)?;
        }
        // Reserve both spellings, even for a missing tracked or referenced
        // setup. A later restore must not create a second implicit default.
        for ext in SIMULATION.0 {
            let candidate = target.with_extension(ext);
            if setup.is_some()
                && candidate
                    .as_os_str()
                    .eq_ignore_ascii_case(new_setup.as_os_str())
            {
                continue;
            }
            let reserved = name(&candidate)?;
            engine.check_rename_dependencies(reserved, reserved)?;
            repo.check_destination(reserved, None)?;
            for entry in fs::read_dir(path.parent().unwrap())? {
                ensure!(
                    !entry?
                        .file_name()
                        .eq_ignore_ascii_case(candidate.file_name().unwrap()),
                    "Rename would adopt another simulation setup"
                );
            }
        }
        let _source = Lease::acquire(path, true)?;
        let _dest = Lease::destination(path, target)?;
        let _sim = Lease::acquire(&old_setup, true)?;
        let _next = Lease::destination(&old_setup, &new_setup)?;
        let details = format!(
            "{} → {} · setup {} → {} · group {:?}",
            path.display(),
            target.display(),
            old_setup.display(),
            new_setup.display(),
            group
        );
        let original_group = group.map(Source::read).transpose()?;
        let marker = intent(path, &details)?;
        let mut published = vec![];
        let mut staged = None;
        let prepare = (|| -> Result<_> {
            for item in setup.iter().chain([&project]) {
                item.publish()?;
                published.push(item);
                item.durable()?;
            }
            owner.verify()?;
            ensure!(
                self.disk.current(path, saved),
                "Project changed during rename"
            );
            let stamp = vcs::fingerprint(target, saved)?;
            staged = Some(owner.stage_record(target)?);
            for item in &published {
                item.verify()?;
            }
            ensure!(
                self.disk.current(path, saved),
                "Project changed during rename"
            );
            ensure!(
                default_setup(path)? == old_setup && default_setup(target)? == new_setup,
                "Setup changed"
            );
            if setup.is_none() {
                ensure!(
                    !new_setup.try_exists()? && !old_setup.try_exists()?,
                    "Setup changed"
                );
            }
            update(target)?;
            if let Some(g) = group {
                eda_engine::commands::rename::sync(g)?;
            }
            Ok(stamp)
        })();
        let stamp = match prepare {
            Ok(stamp) => stamp,
            Err(e) => {
                if let Some((record, p)) = staged
                    && crate::owner::read_record(target).is_ok_and(|r| r.token == record.token)
                {
                    fs::remove_file(p)?;
                }
                if let Some((snapshot, g)) = original_group.zip(group) {
                    snapshot.verify(g).with_context(||format!("Group publication uncertain · verify {details} and .eda/rename.intent · {e:#}"))?;
                }
                for item in published.into_iter().rev() {
                    owner.verify()?;
                    item.retire(true).with_context(|| {
                        format!(
                            "Interrupted rename · verify {details} and .eda/rename.intent · {e:#}"
                        )
                    })?;
                }
                marker.clear()?;
                return Err(e);
            }
        };
        owner.switch(staged.unwrap());
        self.record = owner.record.clone();
        *self.disk.stamp.lock().unwrap() = stamp;
        let cleanup = (|| -> Result<()> {
            owner.verify()?;
            ensure!(
                self.disk.current(&self.record.manifest_path, saved),
                "Files changed after publication"
            );
            for item in published {
                owner.verify()?;
                item.retire(false)?;
            }
            marker.clear()
        })();
        Ok(cleanup.err().map(|e|format!("Rename published · verify {details} and resolve .eda/rename.intent before continuing · {e:#}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::{Client, Operation};
    use eda_engine::fixture;
    use eda_format::project_io::save_all;
    #[test]
    fn rename_fences_an_interrupted_rollback_and_preserves_replacement() -> Result<()> {
        let root = std::env::temp_dir().join(eda_model::Id::new_v4().to_string());
        let path = root.join("Original.edaproj");
        let successor = root.join("Next.edaproj");
        save_all(&path, &fixture::project_only("Title"))?;
        let mut host = Host::start(&path, SessionMode::Visible)?;
        let old = Client::attach(&path)?;
        let rev = host.engine.lock().unwrap().revision();
        let result = host.rename_project(rev, Reviewed::read(&path)?, "Next", None, |new| {
            for p in [&path, new] {
                assert!(matches!(
                    Host::start(p, SessionMode::Visible),
                    Err(HostError::Owner(OwnerError::AlreadyOwned))
                ));
            }
            fs::remove_file(new)?;
            fs::write(new, b"competitor")?;
            anyhow::bail!("group unavailable")
        });
        assert!(result.unwrap_err().to_string().contains("Interrupted"));
        assert_eq!(fs::read(&successor)?, b"competitor");
        assert!(
            old.request(Operation::SaveAll)?
                .error_message
                .unwrap()
                .contains("rename.intent")
        );
        assert!(old.snapshot().is_ok());
        drop(host);
        assert!(Host::start(&path, SessionMode::Visible).is_err());
        assert!(Lease::acquire(&path, true).is_err());
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
