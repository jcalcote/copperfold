use crate::history::retained_versions;
use crate::project_io::{inspect_save_intent, load_project, prior_files, save_all, save_one};
use eda_model::Id;
use std::{env, fs, path::Path, process::Command};

// Only the unit-test executable contains the switch. Exit without unwinding or
// returning to the save code so on-disk state is the evidence after each crash.
pub(super) fn boundary(stage: &str) {
    if env::var("EDA_TEST_CRASH_STAGE").as_deref() == Ok(stage) {
        std::process::exit(86);
    }
}

#[test]
fn crash_child() {
    let Some(path) = env::var_os("EDA_TEST_CRASH_PROJECT") else {
        return;
    };
    let path = Path::new(&path);
    let mut state = load_project(path).unwrap();
    state.schematic.revision += 1;
    state.pcb.revision += 1;
    state.schematic.components[0].value.push_str(" edited");
    state.pcb.components[0].position.x += 100;
    save_all(path, &state).unwrap();
    panic!("injected boundary was never reached");
}

#[test]
fn interrupted_replacements_preserve_readable_versions() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/power_io_routed");
    let original = load_project(&source.join("power_io.edaproj")).unwrap();
    for (stage, first, second, has_backup) in [
        ("before_temp_flush", "prior", "prior", false),
        ("after_temp_flush", "prior", "prior", false),
        ("after_archive", "prior", "prior", true),
        ("before_replace", "prior", "prior", true),
        ("after_replace", "target", "prior", true),
        ("before_intent_removal", "target", "target", true),
    ] {
        let root = env::temp_dir().join(format!("eda Ω crash-{}", Id::new_v4()));
        fs::create_dir(&root).unwrap();
        let manifest = root.join("power_io.edaproj");
        fs::copy(source.join("power_io.edaproj"), &manifest).unwrap();
        for doc in &original.manifest.documents {
            fs::copy(source.join(&doc.path), root.join(&doc.path)).unwrap();
        }
        let status = Command::new(env::current_exe().unwrap())
            .args(["--exact", "save_crash_tests::crash_child"])
            .env("EDA_TEST_CRASH_STAGE", stage)
            .current_dir(root.parent().unwrap())
            .env(
                "EDA_TEST_CRASH_PROJECT",
                manifest.strip_prefix(root.parent().unwrap()).unwrap(),
            )
            .output()
            .unwrap();
        assert_eq!(status.status.code(), Some(86), "{stage}: {status:?}");
        let items = inspect_save_intent(&manifest).unwrap().unwrap();
        assert_eq!(items.len(), 2);
        for (item, expected) in items.iter().zip([first, second]) {
            assert_eq!(item.state, expected, "{stage}: {}", item.path);
            let doc = crate::cfb::read(&root.join(&item.path)).unwrap();
            assert_eq!(
                doc.revision,
                if expected == "prior" {
                    item.prior_revision.unwrap()
                } else {
                    item.target_revision
                }
            );
        }
        let schematic = root.join("power_io.edasch");
        let backups = retained_versions(&schematic, original.schematic.id).unwrap();
        assert_eq!(!backups.is_empty(), has_backup);
        if has_backup {
            assert_eq!(
                fs::read(&backups[0]).unwrap(),
                fs::read(source.join("power_io.edasch")).unwrap()
            );
        }
        let recovered = root.join("recovered");
        materialize_prior_members(&manifest, &recovered).unwrap();
        assert_eq!(
            load_project(&recovered.join("power_io.edaproj")).unwrap(),
            original
        );
        if second == "target" {
            let mut state = load_project(&manifest).unwrap();
            state.schematic.revision += 1;
            save_one(&manifest, &state, state.schematic.id).unwrap();
            assert!(inspect_save_intent(&manifest).unwrap().is_none());
            assert_eq!(load_project(&manifest).unwrap(), state);
        } else {
            assert!(load_project(&manifest).is_err());
            if first == "target" {
                fs::remove_file(&backups[0]).unwrap();
                let missing = root.join("missing-backup");
                assert!(materialize_prior_members(&manifest, &missing).is_err());
                assert!(!missing.exists());
            }
        }
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn retained_text_history_uses_prior_revision_and_keeps_all_recent_versions() {
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/power_io/power_io.edaproj");
    let root = env::temp_dir().join(format!("eda-retention-{}", Id::new_v4()));
    let manifest = root.join("power_io.edaproj");
    let mut state = load_project(&source).unwrap();
    save_all(&manifest, &state).unwrap();
    let path = root.join("fabrication.edaoutjob");
    for revision in 1..=12 {
        state.output_job.revision = revision;
        save_one(&manifest, &state, state.output_job.id).unwrap();
    }
    let paths = retained_versions(&path, state.output_job.id).unwrap();
    assert_eq!(paths.len(), 12);
    for (file, revision) in paths.iter().zip((0..=11).rev()) {
        let text = fs::read_to_string(file).unwrap();
        assert_eq!(
            crate::manifest::parse_output_job(&text).unwrap().revision,
            revision
        );
        assert!(
            file.file_stem()
                .unwrap()
                .to_str()
                .unwrap()
                .contains(&format!("-{revision}-"))
        );
    }
    fs::remove_dir_all(root).unwrap();
}

pub(super) fn after_addition(first: &Path, next: &Path) -> std::io::Result<()> {
    boundary("crash_after_first");
    match env::var("EDA_TEST_CRASH_STAGE").as_deref() {
        Ok("occupied") => fs::write(next, b"foreign"),
        Ok("changed") => {
            fs::write(first, b"changed")?;
            Err(std::io::Error::other("changed after first"))
        }
        Ok("fail_after_first") => Err(std::io::Error::other("after first")),
        _ => Ok(()),
    }
}
pub(super) fn before_membership() -> std::io::Result<()> {
    if env::var("EDA_TEST_CRASH_STAGE").as_deref() == Ok("fail_before_manifest") {
        return Err(std::io::Error::other("before manifest"));
    }
    Ok(())
}

#[test]
fn addition_child() {
    let Some(path) = env::var_os("EDA_TEST_ADDITION") else {
        return;
    };
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let state = load_project(&source).unwrap();
    let documents: Vec<_> = state.manifest.documents.iter().map(|d| d.id).collect();
    let mut ids = documents.clone();
    ids.push(state.manifest.id);
    assert!(crate::project_io::save_additions(Path::new(&path), &state, &ids, &documents).is_err());
}

#[test]
fn first_publication_preserves_prior_membership_and_foreign_changes() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let mut previous = load_project(&source).unwrap().manifest;
    let docs = std::mem::take(&mut previous.documents);
    previous.update_membership();
    for stage in [
        "occupied",
        "changed",
        "fail_after_first",
        "fail_before_manifest",
        "crash_after_first",
        "before_intent_removal",
    ] {
        let dir = env::temp_dir().join(format!("eda-first-{}", Id::new_v4()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("Filter.edaproj");
        fs::write(&path, crate::manifest::write_project(&previous).unwrap()).unwrap();
        let output = Command::new(env::current_exe().unwrap())
            .args(["--exact", "save_crash_tests::addition_child"])
            .env("EDA_TEST_ADDITION", &path)
            .env("EDA_TEST_CRASH_STAGE", stage)
            .output()
            .unwrap();
        let crashed = matches!(stage, "crash_after_first" | "before_intent_removal");
        assert_eq!(
            output.status.code(),
            Some(if crashed { 86 } else { 0 }),
            "{stage} {output:?}"
        );
        let first = dir.join(&docs[0].path);
        if stage == "before_intent_removal" {
            assert_eq!(load_project(&path).unwrap().manifest.documents, docs);
        } else if crashed || stage == "changed" {
            let message = load_project(&path).unwrap_err().to_string();
            assert!(
                message.contains(&docs[0].path) && message.contains("prior-copy"),
                "{message}"
            );
            let copy = dir.join("recovered");
            materialize_prior_members(&path, &copy).unwrap();
            assert_eq!(
                load_project(&copy.join("Filter.edaproj")).unwrap().manifest,
                previous
            );
            if stage == "changed" {
                assert_eq!(fs::read(first).unwrap(), b"changed");
            }
        } else {
            assert_eq!(load_project(&path).unwrap().manifest, previous);
            assert!(!first.exists());
            if stage == "occupied" {
                assert_eq!(fs::read(dir.join(&docs[1].path)).unwrap(), b"foreign");
            } else {
                assert!(docs.iter().all(|d| !dir.join(&d.path).exists()));
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }
}

thread_local! {
    static FAIL_WRITE:std::cell::Cell<Option<(usize,std::io::ErrorKind)>>=const{ std::cell::Cell::new(None) };
}

pub(super) fn before_sync() -> std::io::Result<()> {
    if let Some((left, kind)) = FAIL_WRITE.take() {
        if left == 0 {
            return Err(kind.into());
        }
        FAIL_WRITE.set(Some((left - 1, kind)));
    }
    Ok(())
}

#[test]
fn reviewed_save_can_resume_after_full_disk_or_denied_write() {
    use std::io::ErrorKind;
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    for failure in [ErrorKind::StorageFull, ErrorKind::PermissionDenied] {
        let mut state = load_project(&source).unwrap();
        let root = env::temp_dir().join(format!("eda-write-{}", Id::new_v4()));
        let path = root.join("test.edaproj");
        save_all(&path, &state).unwrap();
        state.schematic.revision += 1;
        state.pcb.revision += 1;
        state.schematic.components[0].value.push_str(" edited");
        state.pcb.components[0].position.x += 100;
        let ids = [state.schematic.id, state.pcb.id];
        FAIL_WRITE.set(Some((1, failure)));
        crate::project_io::save_documents(&path, &state, Some(&ids)).unwrap_err();
        let items = inspect_save_intent(&path).unwrap().unwrap();
        assert_eq!(
            items.iter().map(|item| item.state).collect::<Vec<_>>(),
            ["target", "prior"]
        );
        let mut wrong = state.clone();
        wrong.pcb.components[0].position.x += 1;
        assert!(crate::project_io::resume_documents(&path, &wrong, &ids).is_err());
        crate::project_io::resume_documents(&path, &state, &ids).unwrap();
        assert_eq!(load_project(&path).unwrap(), state);
        assert!(inspect_save_intent(&path).unwrap().is_none());
        fs::remove_dir_all(root).unwrap();
    }
}

fn materialize_prior_members(path: &Path, dir: &Path) -> anyhow::Result<()> {
    let prior = prior_files(path)?;
    fs::create_dir(dir)?;
    for (name, bytes) in prior.files {
        fs::write(dir.join(name), bytes)?;
    }
    Ok(())
}

#[test]
fn forged_complete_intent_never_retires() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let state = load_project(&source).unwrap();
    let root = env::temp_dir().join(format!("forged-{}", Id::new_v4()));
    let manifest = root.join("power_io.edaproj");
    save_all(&manifest, &state).unwrap();
    assert!(inspect_save_intent(&manifest).unwrap().is_none());
    let status = Command::new(env::current_exe().unwrap())
        .args(["--exact", "save_crash_tests::crash_child"])
        .env("EDA_TEST_CRASH_PROJECT", &manifest)
        .env("EDA_TEST_CRASH_STAGE", "before_intent_removal")
        .output()
        .unwrap();
    assert_eq!(status.status.code(), Some(86));
    let path = root.join(".eda/save-all.intent");
    let original: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for truncate in [false, true] {
        let mut j = original.clone();
        j.as_object_mut().unwrap().remove("binding");
        if truncate {
            j["entries"].as_array_mut().unwrap().pop();
        }
        let bytes = serde_json::to_vec(&j).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert!(
            inspect_save_intent(&manifest)
                .unwrap()
                .unwrap()
                .iter()
                .all(|r| r.state == "target")
        );
        assert!(prior_files(&manifest).unwrap().legacy);
        assert!(
            load_project(&manifest)
                .unwrap_err()
                .to_string()
                .contains("Legacy")
        );
        assert!(save_all(&manifest, &state).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
    for field in [
        "path",
        "document_id",
        "target_revision",
        "prior_revision",
        "entries",
    ] {
        let mut j = original.clone();
        if field == "entries" {
            j["entries"].as_array_mut().unwrap().pop();
        } else {
            j["entries"][0][field] = j["entries"][1][field].clone();
            if j == original {
                j["entries"][0][field] = serde_json::json!(9999);
            }
        }
        let bytes = serde_json::to_vec(&j).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert!(inspect_save_intent(&manifest).is_err());
        assert!(load_project(&manifest).is_err());
        assert!(save_all(&manifest, &state).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
    fs::remove_dir_all(root).unwrap();
}

struct Intervention {
    stage: &'static str,
    path: std::path::PathBuf,
    replacement: Option<Vec<u8>>,
}
thread_local! {
    static INTERVENTION: std::cell::Cell<Option<Intervention>> = const { std::cell::Cell::new(None) };
}

pub(super) fn intervene(stage: &str, path: &Path) {
    if let Some(change) = INTERVENTION.take() {
        if change.stage != stage || path != change.path {
            INTERVENTION.set(Some(change));
        } else if let Some(bytes) = change.replacement {
            fs::write(path, bytes).unwrap();
        } else {
            fs::remove_file(path).unwrap();
        }
    }
}

#[test]
fn saves_bind_archive_to_selected_predecessor_even_on_retry() {
    use crate::project_io::{resume_documents, save_documents};
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let original = load_project(&source).unwrap();
    let ids = [original.schematic.id, original.pcb.id];
    let mut edited = original.clone();
    edited.schematic.revision += 1;
    edited.pcb.revision += 1;
    let mut foreign = crate::cfb::read(&source.with_extension("edapcb")).unwrap();
    // A different valid version with exactly the same revision.
    foreign.extra_streams.insert("External".into(), vec![7]);
    for (mode, stage) in [
        ("one", "selected"),
        ("one", "before_archive"),
        ("group", "selected"),
        ("group", "before_archive"),
        ("retry", "before_archive"),
        ("group", "before_replace"),
        ("one", "before_replace"),
    ] {
        for change in ["replace", "delete", "occupy"] {
            if stage == "before_replace" && change != "occupy" {
                continue;
            }
            // Retrying a prior-file replacement requires an existing prior.
            if mode == "retry" && change == "occupy" {
                continue;
            }
            let root = env::temp_dir().join(format!("eda-conflict-{}", Id::new_v4()));
            let project = root.join("power_io.edaproj");
            let path = root.join("power_io.edapcb");
            save_all(&project, &original).unwrap();
            if mode == "retry" {
                FAIL_WRITE.set(Some((1, std::io::ErrorKind::StorageFull)));
                save_documents(&project, &edited, Some(&ids)).unwrap_err();
            }
            if change == "occupy" {
                fs::remove_file(&path).unwrap();
            }
            let replacement = (change != "delete")
                .then(|| crate::project_io::cfb_bytes(&foreign, &root).unwrap());
            INTERVENTION.set(Some(Intervention {
                stage,
                path: path.clone(),
                replacement: replacement.clone(),
            }));
            let error = match mode {
                "one" => save_one(&project, &edited, ids[1]),
                "group" => save_documents(&project, &edited, Some(&ids)),
                _ => resume_documents(&project, &edited, &ids),
            }
            .unwrap_err();
            assert!(INTERVENTION.take().is_none());
            if stage == "before_replace" {
                assert!(
                    matches!(error, crate::FormatError::Io(ref e) if e.kind() == std::io::ErrorKind::AlreadyExists)
                );
                assert!(
                    !root
                        .read_dir()
                        .unwrap()
                        .flatten()
                        .any(|e| e.path().extension().is_some_and(|x| x == "tmp"))
                );
            } else {
                assert!(
                    error.to_string().contains("Changed during save"),
                    "{mode} {stage} {change}: {error}"
                );
            }
            assert_eq!(fs::read(&path).ok(), replacement);
            assert!(retained_versions(&path, ids[1]).unwrap().is_empty());
            let intent = inspect_save_intent(&project).unwrap();
            if mode == "one" {
                assert!(intent.is_none());
                if change != "delete" {
                    assert_eq!(load_project(&project).unwrap(), original);
                } else {
                    assert!(load_project(&project).is_err());
                }
            } else {
                let rows = intent.unwrap();
                assert_eq!(rows[0].state, "target");
                assert_eq!(
                    rows[1].state,
                    if change == "delete" {
                        "missing"
                    } else {
                        "changed"
                    }
                );
                assert_eq!(
                    rows[1].prior_revision,
                    (change != "occupy").then_some(original.pcb.revision)
                );
                assert!(load_project(&project).is_err());
            }
            fs::remove_dir_all(root).unwrap();
        }
    }
}

#[test]
fn reviewed_source_changes_during_render_preserve_foreign_bytes() -> anyhow::Result<()> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let state = load_project(&source)?;
    let mut edit = state.clone();
    edit.pcb.revision += 1;
    for single in [true, false] {
        for (stage, suffix) in [
            ("rendered", "edapcb"),
            ("rendered", "edasch"),
            ("published", "edasch"),
        ] {
            let root = tempfile::tempdir()?;
            let manifest = root.path().canonicalize()?.join("power_io.edaproj");
            save_all(&manifest, &state)?;
            let mut hashes = std::collections::BTreeMap::new();
            for path in state
                .manifest
                .documents
                .iter()
                .map(|d| manifest.with_file_name(&d.path))
                .chain([manifest.clone()])
            {
                hashes.insert(path.clone(), crate::recovery::digest(&fs::read(path)?));
            }
            let mut saves = crate::project_io::SessionSaves::default();
            saves.swap_review(Some(hashes.clone()));
            let path = manifest.with_extension(suffix);
            let mut native = crate::cfb::read(&path)?;
            native
                .extra_streams
                .insert("External".into(), vec![1, 2, 3]);
            let bytes = crate::project_io::cfb_bytes(&native, root.path())?;
            INTERVENTION.set(Some(Intervention {
                stage,
                path: path.clone(),
                replacement: Some(bytes.clone()),
            }));
            let error = saves
                .publish(&manifest, &edit, &[state.pcb.id], single, false)
                .unwrap_err();
            assert!(error.to_string().contains("Changed during save"));
            assert!(INTERVENTION.take().is_none());
            assert_eq!(fs::read(&path)?, bytes);
            assert_eq!(saves.swap_review(None).unwrap()[&path], hashes[&path]);
            if stage == "rendered" {
                assert!(inspect_save_intent(&manifest)?.is_none());
                assert!(
                    retained_versions(&manifest.with_extension("edapcb"), state.pcb.id)?.is_empty()
                );
            }
        }
    }
    Ok(())
}

#[test]
fn parent_and_linked_roots_fail_before_save() -> anyhow::Result<()> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let state = load_project(&source)?;
    let root = tempfile::tempdir()?;
    let parent = root.path().join("other/../unsafe.edaproj");
    assert!(save_all(&parent, &state).is_err());
    assert!(save_one(&parent, &state, state.pcb.id).is_err());
    assert_eq!(root.path().read_dir()?.count(), 0);
    #[cfg(unix)]
    {
        let actual = root.path().join("actual");
        fs::create_dir(&actual)?;
        let alias = root.path().join("alias");
        std::os::unix::fs::symlink(&actual, &alias)?;
        assert!(save_all(&alias.join("project.edaproj"), &state).is_err());
        assert_eq!(actual.read_dir()?.count(), 0);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn relative_history_child() -> anyhow::Result<()> {
    use crate::recovery::{Source, profile, timeline::Review};
    let Ok(mode) = env::var("COPPERFOLD_TEST_RELATIVE_HISTORY") else {
        return Ok(());
    };
    let original = load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )?;
    let relative = Path::new("Power Ω/power_io.edaproj");
    let manifest = std::path::absolute(relative)?;
    let member = manifest.with_extension("edapcb");
    let mut source = Source {
        project: Some(manifest.clone()),
        path: member.clone(),
        id: original.pcb.id,
        revision: original.pcb.revision,
    };
    let mut state = original.clone();
    if mode == "relative" {
        save_all(relative, &state)?;
        let key = profile()?.join("HistoryIndex").join(source.key());
        fs::create_dir_all(&key)?;
        let lock = fs::File::create_new(key.join("lock"))?;
        lock.try_lock()?;
        state.pcb.revision += 1;
        state.pcb.components[0].position.x += 1;
        save_one(relative, &state, state.pcb.id)?;
        let versions = retained_versions(&member, state.pcb.id)?;
        assert_eq!(versions.len(), 1);
        assert!(versions[0].with_extension("retry").exists());
        assert_eq!(load_project(relative)?, state);
    } else {
        state = load_project(&manifest)?;
        state.pcb.revision += 1;
        state.schematic.revision += 1;
        save_all(&manifest, &state)?;
        source.revision = state.pcb.revision;
        let review = Review::read(source, Some(&state.manifest))?;
        assert_eq!(review.events.len(), 2);
        for e in &review.events {
            assert!(
                e.paths()
                    .any(|p| p.starts_with(manifest.with_file_name("History")))
            );
            assert!(!e.native.as_ref().unwrap().with_extension("retry").exists());
        }
        let first = review
            .events
            .iter()
            .position(|e| e.revision == original.pcb.revision)
            .unwrap();
        let bytes = review.events[first].bytes()?;
        review.revert(first, || Ok(()))?;
        assert_eq!(fs::read(&member)?, bytes);
        assert_eq!(load_project(&manifest)?.pcb, original.pcb);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn relative_save_retries_private_marker_after_restart() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    for mode in ["relative", "absolute"] {
        let child = Command::new(env::current_exe()?)
            .args([
                "--exact",
                "save_crash_tests::relative_history_child",
                "--nocapture",
            ])
            .current_dir(root.path())
            .env("XDG_CONFIG_HOME", root.path().join("profile"))
            .env("COPPERFOLD_TEST_RELATIVE_HISTORY", mode)
            .output()?;
        assert!(child.status.success(), "{child:?}");
    }
    Ok(())
}

#[test]
fn replace_while_reviewed_identity_is_held() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sheet.cfsch");
    fs::write(&path, b"prior").unwrap();
    let id = Id::new_v4();
    let held = same_file::Handle::from_path(&path).unwrap();
    crate::history::save_document(&path, id, 1, b"next", |_| Ok(())).unwrap();
    assert_ne!(held, same_file::Handle::from_path(&path).unwrap());
    assert_eq!(fs::read(&path).unwrap(), b"next");
    let backups = retained_versions(&path, id).unwrap();
    assert_eq!(backups.len(), 1);
    assert_eq!(fs::read(&backups[0]).unwrap(), b"prior");
}
