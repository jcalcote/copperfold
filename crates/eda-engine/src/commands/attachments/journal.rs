//! The manifest replacement is the commit point. A staged file and its
//! published name share identity until that decision can be recovered.
use super::*;

#[derive(Serialize, Deserialize)]
struct Intent {
    prior: String,
    target: String,
    delete: bool,
    names: Vec<String>,
    hashes: Vec<String>,
}
fn directory(project: &Path) -> PathBuf {
    project.parent().unwrap().join(".eda/membership")
}
pub fn pending(project: &Path) -> bool {
    directory(project).try_exists().unwrap_or(true)
}
fn sync(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    fs::File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}
fn stage(path: &Path, b: &[u8]) -> Result<()> {
    let mut f = fs::File::create_new(path)?;
    f.write_all(b)?;
    f.sync_all()?;
    Ok(())
}
pub fn recover<T>(project: &Path, reserve: impl FnOnce(&[PathBuf]) -> Result<T>) -> Result<()> {
    if !pending(project) {
        return Ok(());
    }
    let dir = directory(project);
    crate::export::reject_links(&dir)?;
    ordinary(project)?;
    ordinary(&dir.join("intent"))?;
    let raw = fs::read(dir.join("intent"))?;
    let intent: Intent = serde_json::from_slice(&raw)?;
    let current = fs::read(project)?;
    let hash = digest(&current);
    let committed = hash == intent.target;
    ensure!(
        committed || hash == intent.prior,
        "Project changed during attachment save. Preserve .eda/membership and restore the reviewed project before retrying."
    );
    let m = manifest::parse_project(std::str::from_utf8(&current)?)?;
    let root = project.parent().unwrap();
    // Reserve the entire group up front, including absent destinations and
    // the staged identity of a deleted member. A late conflict must leave
    // earlier members available for the same recovery attempt.
    let mut paths = vec![project.to_owned(), dir.join("intent")];
    for (idx, name) in intent.names.iter().enumerate() {
        paths.push(relative(root, name)?);
        paths.push(dir.join(idx.to_string()));
    }
    let _guard = reserve(&paths)?;
    ensure!(
        fs::read(project)? == current && fs::read(dir.join("intent"))? == raw,
        "Membership changed during recovery"
    );
    for (idx, name) in intent.names.iter().enumerate() {
        let member = relative(root, name)?;
        let staged = dir.join(idx.to_string());
        ensure!(
            independent(&member, project)?,
            "Protected attachment path · {name}"
        );
        let expected = committed != intent.delete;
        ensure!(
            expected
                == (m.attachments.values().any(|p| p == name)
                    || m.documents
                        .iter()
                        .any(|d| d.path == *name && kind(&member) == Some(d.kind))),
            "Attachment membership changed · {name}"
        );
        if !staged.try_exists()? {
            continue;
        }
        ensure!(
            staged.symlink_metadata()?.is_file(),
            "Invalid recovery file"
        );
        ensure!(
            intent.hashes.get(idx) == Some(&digest(&fs::read(&staged)?)),
            "Attachment changed during save · preserve {name} and .eda/membership before recovery"
        );
        if member.try_exists()? {
            ensure!(member.symlink_metadata()?.is_file(), "Unsafe recovery path");
            if same_file::is_same_file(&member, &staged)? {
                if !expected {
                    fs::remove_file(&member)?;
                }
            } else {
                ensure!(
                    !expected && !intent.delete,
                    "Recovery conflict at {name} · preserve .eda/membership"
                );
            }
        } else if expected {
            fs::hard_link(&staged, &member)?;
        }
        sync(member.parent().unwrap())?;
        fs::remove_file(staged)?;
    }
    retire(&dir)
}
fn retire(dir: &Path) -> Result<()> {
    // Retire atomically so a restart can distinguish completed cleanup.
    let retired = dir.with_file_name(format!("membership-{}", Id::new_v4()));
    fs::rename(dir, &retired)?;
    sync(dir.parent().unwrap())?;
    fs::remove_file(retired.join("intent"))?;
    fs::remove_dir(retired)?;
    Ok(())
}
type Copies = (Vec<(PathBuf, String, String)>, Vec<(String, Vec<u8>)>);
pub(super) fn publish(
    project: &Path,
    before: &[u8],
    after: &[u8],
    (copies, generated): Copies,
    deletes: Vec<String>,
    check: impl FnOnce(&Path) -> Result<()>,
    save: impl FnOnce() -> Result<(), eda_format::FormatError>,
) -> Result<()> {
    let root = project.parent().unwrap();
    let dir = directory(project);
    let parent = dir.parent().unwrap();
    crate::export::reject_links(parent)?;
    fs::create_dir_all(parent)?;
    ensure!(
        !pending(project),
        "Reopen to recover the interrupted attachment save"
    );
    let temp = tempfile::tempdir_in(parent)?;
    let delete = !deletes.is_empty();
    let mut hashes = deletes
        .iter()
        .map(|n| Ok(digest(&fs::read(root.join(n))?)))
        .collect::<Result<Vec<_>>>()?;
    let mut names = deletes;
    for (i, (src, name, stamp)) in copies.into_iter().enumerate() {
        let (current, b) = inspect(&src)?;
        ensure!(current == stamp, "Source changed · {name}");
        stage(&temp.path().join(i.to_string()), &b)?;
        hashes.push(digest(&b));
        names.push(name);
    }
    for (name, b) in generated {
        stage(&temp.path().join(names.len().to_string()), &b)?;
        hashes.push(digest(&b));
        names.push(name);
    }
    let intent = Intent {
        prior: digest(before),
        target: digest(after),
        names,
        hashes,
        delete,
    };
    stage(&temp.path().join("intent"), &serde_json::to_vec(&intent)?)?;
    sync(temp.path())?;
    // Save As reserves the staged identities until adoption. Windows
    // cannot move a directory containing those open children. Acquire
    // the reservations at the final journal path before publishing links.
    ensure!(fs::read(project)? == before, "Manifest changed");
    let directory_id = same_file::Handle::from_path(temp.path())?;
    fs::rename(temp.path(), &dir)?;
    let _ = temp.keep();
    sync(parent)?;
    let staged = (0..if delete { 0 } else { intent.names.len() })
        .map(|i| dir.join(i.to_string()))
        .chain([dir.join("intent")])
        .map(|p| Ok((same_file::Handle::from_path(&p)?, p)))
        .collect::<Result<Vec<_>>>()?;
    if let Err(error) = check(&dir) {
        // No links have been published yet. A competing creator may have
        // linked a staged file, so never roll back member names here.
        ensure!(
            same_file::Handle::from_path(&dir)? == directory_id
                && staged
                    .iter()
                    .all(|(id, p)| same_file::Handle::from_path(p).is_ok_and(|now| &now == id)),
            "Journal changed during reservation. Inspect {}: {error:#}",
            dir.display()
        );
        for (id, p) in staged {
            drop(id);
            if p != dir.join("intent") {
                fs::remove_file(p)?;
            }
        }
        drop(directory_id);
        retire(&dir)?;
        return Err(error);
    }
    drop(staged);
    drop(directory_id);
    let commit = (|| -> Result<()> {
        ensure!(fs::read(project)? == before, "Manifest changed");
        for (i, name) in intent.names.iter().enumerate() {
            let p = relative(root, name)?;
            ensure!(independent(&p, project)?, "Ownership changed · {name}");
            let staged = dir.join(i.to_string());
            if delete {
                ordinary(&p)?;
                fs::hard_link(&p, &staged)
                    .context("Delete requires hard links on the project volume")?;
                sync(&dir)?;
                fs::remove_file(&p)?;
            } else {
                fs::hard_link(&staged, &p)
                    .context("Copy requires hard links on the project volume")?;
            }
            sync(p.parent().unwrap())?;
        }
        ensure!(fs::read(project)? == before, "Manifest changed");
        for (i, name) in intent.names.iter().enumerate() {
            let p = root.join(name);
            let staged = dir.join(i.to_string());
            ensure!(
                digest(&fs::read(&staged)?) == intent.hashes[i]
                    && (if delete {
                        !p.try_exists()?
                    } else {
                        same_file::is_same_file(&p, &staged)?
                    }),
                "Changed during save · {name}"
            );
        }
        save()?;
        Ok(())
    })();
    let durable = fs::read(project).is_ok_and(|b| b == after);
    // Publication still holds the session reservations for the reviewed paths.
    let cleanup = recover(project, |_| Ok(()));
    // save_one can report a post-commit history pruning error. Never leave
    // the session at a revision older than its published manifest.
    if durable {
        return Ok(());
    }
    cleanup.context("Reopen project to finish attachment recovery")?;
    commit
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_reservation_keeps_a_competing_link() -> Result<()> {
        let root = tempfile::tempdir()?;
        let project = root.path().join("Test.cfproj");
        let other = root.path().join("competitor.txt");
        fs::write(&project, b"original")?;
        let result = publish(
            &project,
            b"original",
            b"updated",
            (vec![], vec![("competitor.txt".into(), b"content".to_vec())]),
            vec![],
            |dir| {
                fs::hard_link(dir.join("0"), &other)?;
                bail!("occupied")
            },
            || unreachable!(),
        );
        assert_eq!(result.unwrap_err().to_string(), "occupied");
        assert_eq!(fs::read(other)?, b"content");
        assert!(!pending(&project));
        Ok(())
    }

    #[test]
    fn mixed_restart_reserves_complete_batch_on_both_sides_of_commit() -> Result<()> {
        for committed in [false, true] {
            for delete in [false, true] {
                let tmp = tempfile::Builder::new().prefix("mixed").tempdir()?;
                let project = tmp.path().join("Demo.edaproj");
                let empty = crate::fixture::project_only("Demo");
                let mut with_files = empty.clone();
                let source = crate::fixture::empty_project("Source");
                with_files.output_job = source.output_job;
                with_files.manifest.documents.push(
                    source
                        .manifest
                        .documents
                        .into_iter()
                        .find(|d| d.kind == DocumentKind::OutputJob)
                        .unwrap(),
                );
                with_files
                    .manifest
                    .attachments
                    .insert(Id::new_v4(), "doc.txt".into());
                with_files.manifest.update_membership();
                let before = manifest::write_project(if delete {
                    &with_files.manifest
                } else {
                    &empty.manifest
                })?;
                let after = manifest::write_project(if delete {
                    &empty.manifest
                } else {
                    &with_files.manifest
                })?;
                fs::write(&project, if committed { &after } else { &before })?;
                let dir = directory(&project);
                fs::create_dir_all(&dir)?;
                let mut i = Intent {
                    prior: digest(before.as_bytes()),
                    target: digest(after.as_bytes()),
                    delete,
                    names: vec![
                        "doc.txt".into(),
                        with_files.manifest.documents[0].path.clone(),
                    ],
                    hashes: vec![],
                };
                for (index, bytes) in [
                    b"review".to_vec(),
                    manifest::write_output_job(&with_files.output_job)?.into_bytes(),
                ]
                .into_iter()
                .enumerate()
                {
                    let path = dir.join(index.to_string());
                    fs::write(&path, &bytes)?;
                    i.hashes.push(digest(&bytes));
                    if !delete {
                        fs::hard_link(path, tmp.path().join(&i.names[index]))?;
                    }
                }
                fs::write(dir.join("intent"), serde_json::to_vec(&i)?)?;
                assert!(
                    recover(&project, |paths| -> Result<()> {
                        assert!(paths.contains(&tmp.path().join(&i.names[1])));
                        bail!("Held lease")
                    })
                    .is_err()
                );
                assert!(pending(&project) && dir.join("0").exists() && dir.join("1").exists());
                recover(&project, |_| Ok(()))?;
                assert_eq!(
                    project_io::load_project(&project)?,
                    if committed != delete {
                        with_files
                    } else {
                        empty
                    }
                );
                for n in i.names {
                    assert_eq!(tmp.path().join(n).exists(), committed != delete);
                }
            }
        }
        Ok(())
    }
    #[test]
    fn restart_detects_changes_and_recovers_interrupted_delete_and_copy() -> Result<()> {
        let temp = tempfile::Builder::new().prefix("membership").tempdir()?;
        let project = temp.path().join("Demo.edaproj");
        let mut state = crate::fixture::project_only("Demo");
        let member = temp.path().join("doc.txt");
        for delete in [false, true] {
            if delete {
                state
                    .manifest
                    .attachments
                    .insert(Id::new_v4(), "doc.txt".into());
            }
            project_io::save_all(&project, &state)?;
            let dir = directory(&project);
            fs::create_dir_all(&dir)?;
            let staged = dir.join("0");
            fs::write(&staged, b"reviewed")?;
            let i = Intent {
                prior: digest(&fs::read(&project)?),
                target: "future".into(),
                names: vec!["doc.txt".into()],
                hashes: vec![digest(b"reviewed")],
                delete,
            };
            fs::write(dir.join("intent"), serde_json::to_vec(&i)?)?;
            if !delete {
                fs::hard_link(&staged, &member)?;
                fs::write(&member, b"changed")?;
                assert!(recover(&project, |_| Ok(())).is_err());
                assert_eq!(fs::read(&member)?, b"changed");
                fs::write(&member, b"reviewed")?;
            }
            recover(&project, |_| Ok(()))?;
            assert_eq!(member.exists(), delete);
            assert!(!pending(&project));
        }
        Ok(())
    }
}
