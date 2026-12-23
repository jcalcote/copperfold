use super::*;
use anyhow::{Context, Result, ensure};
use std::{fs, io::Write, path::Path};

fn target(path: &Path) -> Result<Option<same_file::Handle>> {
    ensure!(
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("csv")),
        "Choose a .csv file"
    );
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            ensure!(
                meta.is_file() && !meta.permissions().readonly(),
                "Choose a writable regular CSV file, outside project data"
            );
            let file = fs::OpenOptions::new().write(true).open(path)?;
            Ok(Some(same_file::Handle::from_file(file)?))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn protect(
    path: &Path,
    existing: Option<&same_file::Handle>,
    project: &Path,
    state: &ProjectState,
) -> Result<()> {
    let root = project.parent().context("Missing project folder")?;
    let members = state
        .manifest
        .documents
        .iter()
        .map(|d| &d.path)
        .chain(state.manifest.attachments.values())
        .map(|p| root.join(p));
    for file in std::iter::once(project.to_owned()).chain(members) {
        let alias = if let Some(handle) = existing
            && file.try_exists()?
        {
            &same_file::Handle::from_path(&file)? == handle
        } else {
            false
        };
        ensure!(
            !alias && file != path,
            "Choose another file. {} belongs to the project",
            file.display()
        );
    }
    Ok(())
}

fn replace(
    path: &Path,
    existing: Option<same_file::Handle>,
    stage: impl FnOnce(&mut fs::File) -> Result<()>,
) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().context("Choose a CSV folder")?)?;
    stage(tmp.as_file_mut())?;
    tmp.as_file().sync_all()?;
    ensure!(
        existing == target(path)?,
        "Destination changed. Review the CSV and retry"
    );
    if existing.is_some() {
        drop(existing);
        tmp.persist(path)?;
    } else {
        tmp.persist_noclobber(path)?;
    }
    Ok(())
}

pub(super) fn save(
    app: &DesktopApp,
    path: &Path,
    review: &Review,
    revision: ProjectRevision,
) -> Result<()> {
    let csv = review.csv.as_ref().map_err(|e| anyhow::anyhow!("{e}"))?;
    let existing = target(path)?;
    for editor in app.editors() {
        if let Some(s) = &editor.state {
            protect(
                path,
                existing.as_ref(),
                &editor.client.record.manifest_path,
                s,
            )?;
        }
    }
    replace(path, existing, |file| {
        file.write_all(csv.as_bytes())?;
        let r = app.client.request(Operation::BomSnapshot)?;
        ensure!(
            r.error_code.is_none() && r.project_revision == revision,
            "Project changed or unavailable. Review current data and retry"
        );
        Ok(())
    })
}

#[test]
fn csv_failure_preserves_old_bytes_and_rejects_project_aliases() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("order.csv");
    fs::write(&path, "old")?;
    assert!(
        replace(&path, target(&path)?, |file| {
            file.write_all(b"cut")?;
            anyhow::bail!("interrupted")
        })
        .is_err()
    );
    assert_eq!(fs::read(&path)?, b"old");
    assert!(target(&path.with_extension("txt")).is_err());
    let state = eda_engine::fixture::power_io();
    let project = folder.path().join("board.edaproj");
    fs::hard_link(&path, &project)?;
    assert!(protect(&path, target(&path)?.as_ref(), &project, &state).is_err());
    fs::remove_file(project)?;
    replace(&path, target(&path)?, |file| Ok(file.write_all(b"new")?))?;
    assert_eq!(fs::read(&path)?, b"new");
    Ok(())
}
