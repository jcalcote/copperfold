use eda_engine::{
    Engine,
    undo::Origin,
    vcs::{Action, Repo, Report, compare},
};
use eda_format::project_io::{load_project, save_all};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
fn git(root: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{args:?} {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap().trim().into()
}
fn setup(dir: &Path) -> PathBuf {
    setup_in(dir, dir)
}
fn assert_test_root(root: &Path, dir: &Path) {
    let top = git(dir, &["rev-parse", "--show-toplevel"]);
    assert_eq!(fs::canonicalize(top).unwrap(), root.canonicalize().unwrap());
}
fn setup_in(root: &Path, dir: &Path) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let mut state = load_project(&src).unwrap();
    use eda_model::project::AssemblyOutput::{BillOfMaterials, PickPlace};
    state.output_job.set_assembly_enabled(BillOfMaterials, true);
    state.output_job.set_assembly_enabled(PickPlace, true);
    let path = dir.join("Power IO.edaproj");
    save_all(&path, &state).unwrap();
    let repo = Repo::new(&path);
    // Exercise fresh initialization unless we need a parent for a nested project
    // or Repo::init would reuse an enclosing worktree containing TMPDIR.
    if root != dir || repo.exists() {
        git(root, &["init", "-b", "main"]);
        assert_test_root(root, dir);
    }
    repo.init().unwrap();
    assert_test_root(root, dir);
    git(dir, &["config", "--local", "user.name", "Copperfold Test"]);
    git(
        dir,
        &["config", "--local", "user.email", "test@example.invalid"],
    );
    git(dir, &["config", "--local", "commit.gpgsign", "false"]);
    path
}
fn run(p: &Path, engine: &mut Engine, a: Action) -> Report {
    let r = Repo::new(p);
    let stamp = r.status(engine.snapshot()).unwrap().stamp;
    r.run(a, engine, &stamp, false, Origin::Desktop).unwrap()
}
#[test]
fn setup_preserves_enclosing_repository_config() {
    let outer = tempfile::tempdir().unwrap();
    let root = outer.path();
    git(root, &["init", "-b", "main"]);
    assert_test_root(root, root);
    git(root, &["config", "--local", "user.name", "Outer sentinel"]);
    let config = root.join(".git/config");
    let before = fs::read(&config).unwrap();

    let inner = tempfile::tempdir_in(root).unwrap();
    setup(inner.path());
    assert_eq!(fs::read(config).unwrap(), before);
    assert_eq!(
        git(inner.path(), &["config", "--local", "user.name"]),
        "Copperfold Test"
    );
}
#[test]
fn scoped_commits_history_restore_and_release() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let folder = root.join("design with spaces");
    let p = setup_in(root, &folder);
    let mut e = Engine::new(load_project(&p).unwrap());
    fs::write(root.join("note"), "other work").unwrap();
    git(root, &["add", "note"]);
    let base = run(&p, &mut e, Action::Commit("First revision".into())).status;
    assert!(base.files.is_empty(), "{:?}", base.files);
    assert_eq!(git(root, &["diff", "--cached", "--name-only"]), "note");
    assert!(!git(root, &["ls-tree", "-r", "--name-only", "HEAD"]).contains(".eda/"));
    git(root, &["commit", "-m", "note"]);
    run(&p, &mut e, Action::Tag("A".into()));
    let dest = root.join("output");
    run(
        &p,
        &mut e,
        Action::Release {
            tag: "A".into(),
            destination: dest.clone(),
        },
    );
    let receipt = fs::read_to_string(dest.join("release.json")).unwrap();
    for file in [
        "pick-place.csv",
        "bill-of-materials.csv",
        "top_copper.gbr",
        "board_outline.gbr",
    ] {
        assert!(dest.join("Outputs").join(file).is_file());
        assert!(receipt.contains(file));
    }
    assert!(receipt.contains(".drl"));
    assert!(receipt.contains(&git(root, &["rev-parse", "HEAD"])));
    assert_eq!(
        load_project(&dest.join("Source/Power IO.edaproj")).unwrap(),
        *e.snapshot()
    );
    let mut state = e.snapshot().clone();
    state.schematic.components[0].value = "reviewed".into();
    save_all(&p, &state).unwrap();
    e = Engine::new(load_project(&p).unwrap());
    let r = run(&p, &mut e, Action::Compare(base.head.clone()));
    assert!(
        r.comparison
            .unwrap()
            .rows
            .iter()
            .any(|s| s.contains("reviewed"))
    );
    run(&p, &mut e, Action::Commit("Value".into()));
    run(&p, &mut e, Action::Restore(base.head));
    assert_ne!(e.snapshot().schematic.components[0].value, "reviewed");
    assert!(e.undo_tip().is_some());
    assert!(!e.dirty_documents().is_empty());
}
#[test]
fn local_remote_branch_tag_and_fast_forward() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let p = setup(root);
    let mut e = Engine::new(load_project(&p).unwrap());
    let base = run(&p, &mut e, Action::Commit("A".into())).status;
    let bare = tempfile::tempdir().unwrap();
    git(bare.path(), &["init", "--bare", "-b", "main"]);
    git(
        root,
        &["remote", "add", "origin", bare.path().to_str().unwrap()],
    );
    run(&p, &mut e, Action::Push("origin".into()));
    assert_eq!(git(bare.path(), &["rev-parse", "HEAD"]), base.head);
    run(&p, &mut e, Action::Branch("layout".into()));
    let mut changed = e.snapshot().clone();
    changed.schematic.components[0].value = "test".into();
    save_all(&p, &changed).unwrap();
    e = Engine::new(load_project(&p).unwrap());
    let second = run(&p, &mut e, Action::Commit("B".into())).status.head;
    git(root, &["push", "origin", "layout:main"]);
    let rev = e.revision();
    run(&p, &mut e, Action::Switch("main".into()));
    assert_ne!(rev, e.revision());
    assert_ne!(e.snapshot().schematic.components[0].value, "test");
    run(&p, &mut e, Action::Fetch("origin".into()));
    let r = run(&p, &mut e, Action::FastForward("origin".into()));
    assert_eq!(r.status.head, second);
    assert_eq!(e.snapshot().schematic.components[0].value, "test");
}
#[test]
fn merge_independent_changes_refuse_same_object() {
    let a = eda_engine::fixture::power_io();
    let mut b = a.clone();
    let mut c = a.clone();
    b.schematic.components[0].value = "left".into();
    c.schematic.components[1].value = "right".into();
    let out = compare::merge(&a, &b, &c).unwrap();
    assert_eq!(out.schematic.components[0].value, "left");
    assert_eq!(out.schematic.components[1].value, "right");
    c.schematic.components[0].value = "conflict".into();
    assert!(compare::merge(&a, &b, &c).is_err());
}

#[test]
fn stale_review_partial_staging_and_conflict_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let p = setup(root);
    let mut e = Engine::new(load_project(&p).unwrap());
    let setup = root.join("experiment.edasim");
    fs::write(&setup, "base\n").unwrap();
    let first = run(&p, &mut e, Action::Commit("base".into())).status;
    let repo = Repo::new(&p);
    fs::write(&setup, "new\n").unwrap();
    let stale = repo.run(
        Action::Commit("stale".into()),
        &mut e,
        &first.stamp,
        false,
        Origin::Desktop,
    );
    assert!(stale.err().unwrap().to_string().contains("Refresh"));
    git(root, &["add", "experiment.edasim"]);
    fs::write(&setup, "ours\n").unwrap();
    let stamp = repo.status(e.snapshot()).unwrap().stamp;
    assert!(
        repo.run(
            Action::Commit("partial".into()),
            &mut e,
            &stamp,
            false,
            Origin::Desktop
        )
        .is_err()
    );
    assert_eq!(git(root, &["show", ":experiment.edasim"]), "new");
    git(root, &["commit", "-am", "ours"]);
    git(root, &["switch", "-c", "other", &first.head]);
    fs::write(&setup, "theirs\n").unwrap();
    git(root, &["commit", "-am", "theirs"]);
    git(root, &["switch", "main"]);
    assert!(
        !Command::new("git")
            .args(["merge", "other"])
            .current_dir(root)
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(
        repo.status(e.snapshot()).unwrap().files["experiment.edasim"],
        "UU"
    );
    assert_eq!(
        repo.conflict_inputs("experiment.edasim").unwrap(),
        [b"ours\n".to_vec(), b"theirs\n".to_vec()]
    );
    let block = root.join(".eda/conflicts");
    fs::create_dir_all(block.parent().unwrap()).unwrap();
    fs::write(&block, "blocked").unwrap();
    let stamp = repo.status(e.snapshot()).unwrap().stamp;
    let before = fs::read(&setup).unwrap();
    assert!(
        repo.run(
            Action::Resolve {
                path: "experiment.edasim".into(),
                theirs: false
            },
            &mut e,
            &stamp,
            false,
            Origin::Desktop
        )
        .is_err()
    );
    assert_eq!(fs::read(&setup).unwrap(), before);
    assert_eq!(repo.status(e.snapshot()).unwrap().stamp, stamp);
    fs::remove_file(block).unwrap();
    let r = run(
        &p,
        &mut e,
        Action::Resolve {
            path: "experiment.edasim".into(),
            theirs: true,
        },
    );
    assert_eq!(git(root, &["show", ":experiment.edasim"]), "theirs");
    assert_eq!(r.status.files["experiment.edasim"], "M ");
    let backup = fs::read_dir(root.join(".eda/conflicts"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(
        fs::read_to_string(backup.join("experiment.edasim"))
            .unwrap()
            .contains("<<<<<<<")
    );
    assert_eq!(
        fs::read(backup.join("ours/experiment.edasim")).unwrap(),
        b"ours\n"
    );
    assert_eq!(
        fs::read(backup.join("theirs/experiment.edasim")).unwrap(),
        b"theirs\n"
    );
}

#[test]
fn coherent_eco_checkout_and_merge_from_another_branch() {
    use eda_engine::{Command as Edit, eco};
    let dir = tempfile::tempdir().unwrap();
    let p = setup(dir.path());
    let mut e = Engine::new(load_project(&p).unwrap());
    let base = run(&p, &mut e, Action::Commit("routed".into())).status.head;
    run(&p, &mut e, Action::Branch("rename".into()));
    let id = e
        .snapshot()
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "TP4")
        .unwrap()
        .id;
    e.execute(
        e.revision(),
        Edit::SetComponent {
            component_id: id,
            designator: Some("TP40".into()),
            value: None,
            footprint_id: None,
        },
    )
    .unwrap();
    let proposal = eco::propose(e.snapshot(), e.revision());
    assert!(!proposal.rows.is_empty());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    e.execute(
        e.revision(),
        Edit::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
    save_all(&p, e.snapshot()).unwrap();
    e = Engine::new(load_project(&p).unwrap());
    let diff = run(&p, &mut e, Action::Compare(base)).comparison.unwrap();
    for page in ["PCB", "Sheet"] {
        assert!(
            diff.shapes
                .iter()
                .any(|s| s.kind == 1 && s.page.starts_with(page)),
            "{:?}",
            diff.rows
        );
    }
    let updated = run(
        &p,
        &mut e,
        Action::Commit("rename TP4 and update board".into()),
    )
    .status
    .head;
    let clone = tempfile::tempdir().unwrap();
    git(
        dir.path(),
        &["clone", "--local", ".", clone.path().to_str().unwrap()],
    );
    let reopened = load_project(&clone.path().join(p.file_name().unwrap())).unwrap();
    assert_eq!(reopened, *e.snapshot());
    assert!(eco::propose(&reopened, e.revision()).rows.is_empty());
    run(&p, &mut e, Action::Switch("main".into()));
    let before = e.snapshot().clone();
    let preview = run(&p, &mut e, Action::MergePreview(updated.clone()))
        .comparison
        .unwrap();
    assert!(preview.rows.iter().any(|line| line.contains("TP40")));
    assert_eq!(*e.snapshot(), before);
    run(&p, &mut e, Action::ApplyMerge(updated));
    assert!(
        e.snapshot()
            .pcb
            .components
            .iter()
            .any(|c| c.designator == "TP40")
    );
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    let tip = e.undo_tip().unwrap();
    e.execute(
        e.revision(),
        Edit::Undo {
            transaction_id: tip,
        },
    )
    .unwrap();
    assert!(e.dirty_documents().is_empty());
}

#[test]
fn rename_commits_both_paths_and_manifest_without_staging_unrelated_work() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let p = setup(root);
    let mut e = Engine::new(load_project(&p).unwrap());
    run(&p, &mut e, Action::Commit("Initial".into()));
    let id = e.snapshot().pcb.id;
    let bytes = fs::read(root.join("power_io.edapcb")).unwrap();
    fs::write(root.join("note"), "independent").unwrap();
    git(root, &["add", "note"]);
    fs::write(root.join(".git/info/exclude"), "ignored.edapcb\n").unwrap();
    assert!(e.rename_document(&p, id, "ignored").is_err());
    e.rename_document(&p, id, "Controller B").unwrap();
    let s = Repo::new(&p).status(e.snapshot()).unwrap();
    for name in ["Power IO.edaproj", "power_io.edapcb", "Controller B.edapcb"] {
        assert!(s.files.contains_key(name), "{:?}", s.files);
    }
    assert!(
        run(&p, &mut e, Action::Commit("Rename PCB".into()))
            .status
            .files
            .is_empty()
    );
    assert_eq!(git(root, &["diff", "--cached", "--name-only"]), "note");
    assert!(
        git(root, &["diff", "--name-status", "-M", "HEAD~", "HEAD"])
            .contains("R100\tpower_io.edapcb\tController B.edapcb")
    );
    assert_eq!(bytes, fs::read(root.join("Controller B.edapcb")).unwrap());
    assert_eq!(load_project(&p).unwrap(), *e.snapshot());
}

#[test]
fn tagged_release_requires_the_selected_folder_to_pass() {
    use eda_engine::{Command::EditOutputs, outputs::Edit::*};
    use eda_model::outputs::Generator::*;
    for (name, links, broken, ok) in [
        (
            "Complete",
            vec![Gerber, Drill, Bom, PickPlace, Drc],
            false,
            true,
        ),
        (
            "Unchecked",
            vec![Gerber, Drill, Bom, PickPlace],
            false,
            false,
        ),
        ("Assembly", vec![Bom, PickPlace], false, false),
        (
            "Broken",
            vec![Gerber, Drill, Bom, PickPlace, Drc],
            true,
            false,
        ),
    ] {
        let d = tempfile::tempdir().unwrap();
        let path = setup(d.path());
        let mut e = Engine::new(load_project(&path).unwrap());
        for edit in [
            AddFolder {
                name: name.into(),
                child: name.into(),
            },
            SetLinks { links },
        ] {
            e.execute(e.revision(), EditOutputs { edit }).unwrap();
        }
        let mut s = e.snapshot().clone();
        if broken {
            s.pcb.tracks.clear();
        }
        let out = d.path().join("direct");
        let status = eda_engine::export::generate(&s, e.revision(), &out)
            .unwrap()
            .validation_status;
        assert_eq!(
            status,
            if ok {
                "passed"
            } else if broken {
                "validation_failed"
            } else {
                "not_checked"
            }
        );
        fs::remove_dir_all(out).unwrap();
        save_all(&path, &s).unwrap();
        let mut e = Engine::new(load_project(&path).unwrap());
        run(&path, &mut e, Action::Commit(name.into()));
        run(&path, &mut e, Action::Tag("A".into()));
        let repo = Repo::new(&path);
        let dest = d.path().join("release");
        let stamp = repo.status(e.snapshot()).unwrap().stamp;
        let result = repo.run(
            Action::Release {
                tag: "A".into(),
                destination: dest.clone(),
            },
            &mut e,
            &stamp,
            false,
            Origin::Desktop,
        );
        assert_eq!(result.is_ok(), ok, "{name}: {:?}", result.err());
        assert_eq!(dest.exists(), ok);
        if ok {
            assert!(dest.join("Outputs/Complete/drc.json").is_file());
        }
    }
}

#[test]
fn another_jobs_complete_stack_cannot_supply_missing_inner() {
    use eda_engine::{Command, outputs::Edit};
    let dir = tempfile::tempdir().unwrap();
    let path = setup(dir.path());
    let mut e = Engine::new(load_project(&path).unwrap());
    e.execute(
        e.revision(),
        Command::SetStack {
            stack: eda_model::stack::preset(4),
        },
    )
    .unwrap();
    e.execute(
        e.revision(),
        Command::EditOutputs {
            edit: Edit::DuplicateJob {
                name: "Subset".into(),
            },
        },
    )
    .unwrap();
    let mut s = e.snapshot().clone();
    let removed = eda_model::Layer::Inner(2).gerber();
    s.output_job.gerber_layers.retain(|l| l != &removed);
    assert!(
        s.output_job.layout.as_ref().unwrap().inactive[0]
            .1
            .gerber_layers
            .contains(&removed)
    );
    save_all(&path, &s).unwrap();
    let mut e = Engine::new(load_project(&path).unwrap());
    run(&path, &mut e, Action::Commit("Subset".into()));
    run(&path, &mut e, Action::Tag("B".into()));
    let repo = Repo::new(&path);
    let dest = dir.path().join("incomplete");
    let stamp = repo.status(e.snapshot()).unwrap().stamp;
    let result = repo.run(
        Action::Release {
            tag: "B".into(),
            destination: dest.clone(),
        },
        &mut e,
        &stamp,
        false,
        Origin::Desktop,
    );
    assert!(result.err().unwrap().to_string().contains("inner foil"));
    assert!(!dest.exists());
}

#[test]
fn rename_chain_tracks_unique_original_after_restart() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path();
    let old = setup(root);
    let mut e = Engine::new(load_project(&old).unwrap());
    let base = run(&old, &mut e, Action::Commit("base".into())).status.head;
    fs::write(root.join("Other.edagroup"), "group").unwrap();
    fs::write(root.join("note"), "unrelated").unwrap();
    git(root, &["add", "note"]);
    let id = e.snapshot().pcb.id;
    e.rename_document(&old, id, "Final").unwrap();
    let p = root.join("Final.edaproj");
    let temp = root.join("Middle.edaproj");
    fs::rename(old, &temp).unwrap();
    fs::rename(temp, &p).unwrap();
    let mut restarted = Engine::new(load_project(&p).unwrap());
    let r = Repo::new(&p);
    let status = r.status(restarted.snapshot()).unwrap();
    assert_eq!(status.files.len(), 4, "{:?}", status.files);
    assert!(status.files.contains_key("Power IO.edaproj"));
    assert!(status.files.contains_key("power_io.edapcb"));
    assert!(status.files.contains_key("Final.edaproj"));
    assert!(status.files.contains_key("Final.edapcb"));
    assert_eq!(git(root, &["diff", "--cached", "--name-only"]), "note");
    run(&p, &mut restarted, Action::Commit("Rename files".into()));
    assert_eq!(git(root, &["diff", "--cached", "--name-only"]), "note");
    assert_eq!(
        git(root, &["ls-tree", "--name-only", "HEAD"])
            .lines()
            .filter(|n| n.ends_with(".edaproj"))
            .collect::<Vec<_>>(),
        vec!["Final.edaproj"]
    );
    assert!(
        run(&p, &mut restarted, Action::Compare(base))
            .comparison
            .is_some()
    );
}

#[test]
fn rename_refuses_missing_folded_index_paths_and_allows_own_case_change() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path();
    let p = setup(root);
    let mut e = Engine::new(load_project(&p).unwrap());
    let id = e.snapshot().schematic.id;
    let missing = ["Missing.edasch", "Adopt.edasim"];
    for path in missing {
        fs::write(root.join(path), "other").unwrap();
    }
    git(root, &["add", "--", missing[0], missing[1]]);
    git(root, &["commit", "-m", "Unrelated files"]);
    run(&p, &mut e, Action::Commit("Design".into()));
    for path in missing {
        fs::remove_file(root.join(path)).unwrap();
    }
    git(root, &["config", "core.ignorecase", "true"]);
    let before = git(root, &["status", "--porcelain"]);
    assert!(e.rename_document(&p, id, "missing").is_err());
    assert!(e.rename_document(&p, id, "POWER_IO").is_err());
    assert!(
        Repo::new(&p)
            .check_destination("adopt.edasim", None)
            .is_err()
    );
    assert_eq!(git(root, &["status", "--porcelain"]), before);
    git(root, &["config", "core.ignorecase", "false"]);
    e.rename_document(&p, id, "POWER_IO").unwrap();
    assert!(root.join("POWER_IO.edasch").is_file());
}

#[test]
fn insight_status_distinguishes_ignored_from_tracked_in_nested_project() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("nested project");
    let p = setup_in(root.path(), &dir);
    let mut state = load_project(&p).unwrap();
    state
        .manifest
        .attachments
        .insert(eda_model::Id::new_v4(), "Ignored.txt".into());
    state.manifest.sync_display_order();
    save_all(&p, &state).unwrap();
    fs::write(dir.join("Ignored.txt"), "ignored").unwrap();
    fs::write(dir.join(".gitignore"), "Ignored.txt\n.eda/\n").unwrap();
    git(&dir, &["add", "power_io.edasch"]);
    let status = Repo::new(&p).status(&state).unwrap();
    assert!(status.tracked.contains("power_io.edasch"));
    assert!(!status.tracked.contains("Ignored.txt"));
    assert!(!status.files.contains_key("Ignored.txt"));
}

#[test]
fn review_covers_destination_tracking_and_all_project_paths() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let p = setup(dir);
    let mut e = Engine::new(load_project(&p).unwrap());
    let setup = dir.join("café.edasim");
    fs::write(&setup, b"initial").unwrap();
    let base = run(&p, &mut e, Action::Commit("Initial".into())).status;
    assert_eq!(base.tracking, "No upstream");
    assert!(base.history[0].1.contains("Copperfold Test"));
    let first = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    for target in [&first, &other] {
        git(target.path(), &["init", "--bare", "-b", "main"]);
    }
    git(
        dir,
        &["remote", "add", "origin", first.path().to_str().unwrap()],
    );
    let r = Repo::new(&p);
    let reviewed = r.status(e.snapshot()).unwrap();
    let push = Action::Push("origin".into());
    git(
        dir,
        &[
            "remote",
            "set-url",
            "--push",
            "origin",
            other.path().to_str().unwrap(),
        ],
    );
    assert!(
        r.run(
            push.clone(),
            &mut e,
            &reviewed.stamp,
            false,
            Origin::Desktop
        )
        .is_err()
    );
    git(
        dir,
        &[
            "remote",
            "set-url",
            "--add",
            "--push",
            "origin",
            first.path().to_str().unwrap(),
        ],
    );
    let multiple = r.status(e.snapshot()).unwrap();
    assert!(
        r.run(
            push.clone(),
            &mut e,
            &multiple.stamp,
            false,
            Origin::Desktop
        )
        .is_err()
    );
    for target in [&first, &other] {
        assert!(git(target.path(), &["branch", "-a"]).is_empty());
    }
    git(dir, &["config", "--unset-all", "remote.origin.pushurl"]);
    git(dir, &["config", "push.followTags", "true"]);
    git(dir, &["tag", "-a", "candidate", "-m", "Local only"]);
    run(&p, &mut e, push);
    assert!(git(first.path(), &["tag"]).is_empty());
    git(dir, &["branch", "-u", "origin/main"]);
    assert!(
        r.status(e.snapshot())
            .unwrap()
            .tracking
            .contains("up to date")
    );
    fs::write(&setup, b"reviewed").unwrap();
    let review = r.status(e.snapshot()).unwrap();
    fs::write(&setup, b"changed").unwrap();
    assert!(
        r.run(
            Action::Commit("stale".into()),
            &mut e,
            &review.stamp,
            false,
            Origin::Desktop
        )
        .is_err()
    );
    git(dir, &["rm", "-f", "café.edasim"]);
    let review = r.status(e.snapshot()).unwrap();
    assert_eq!(review.files["café.edasim"], "D ");
    let result = run(&p, &mut e, Action::Commit("deleted".into())).status;
    assert!(result.tracking.contains("ahead 1"));
    assert!(result.files.is_empty());
    assert_eq!(
        git(
            dir,
            &[
                "diff",
                "--name-status",
                "HEAD~",
                "HEAD",
                "--",
                "café.edasim"
            ]
        )
        .chars()
        .next(),
        Some('D')
    );
}

#[test]
fn compare_reports_both_wire_paths_and_optional_document_changes() {
    let old = eda_engine::fixture::power_io();
    let mut new = old.clone();
    new.schematic.wires[0].vertices[0].x += 1;
    let w = &new.schematic.wires[0];
    let diff = compare::diff(&old, &new).unwrap();
    assert!(diff.rows.iter().any(|row| row.contains(&w.id.to_string())
        && row.contains("vertices")
        && row.contains("→")));
    for kind in [-1, 1] {
        assert!(diff.shapes.iter().any(|s| {
            s.kind == kind
                && s.points
                    == if kind == 1 {
                        &w.vertices
                    } else {
                        &old.schematic.wires[0].vertices
                    }
                    .as_slice()
        }));
    }
    new.drawings.insert(
        eda_model::Id::new_v4(),
        eda_model::project::DrawingFile {
            id: eda_model::Id::new_v4(),
            revision: 1,
            content: serde_json::json!({}),
        },
    );
    assert!(
        compare::diff(&old, &new)
            .unwrap()
            .rows
            .iter()
            .any(|s| s.contains("drawings"))
    );
    assert!(
        compare::diff(&new, &old)
            .unwrap()
            .rows
            .iter()
            .any(|s| s.contains("drawings"))
    );
}

#[test]
fn ignored_worktree_copy_must_not_replace_reviewed_deletion() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let p = setup(root);
    let mut e = Engine::new(load_project(&p).unwrap());
    let x = root.join("x.edasim");
    fs::write(&x, "public").unwrap();
    let first = run(&p, &mut e, Action::Commit("base".into())).status;
    git(root, &["rm", "--cached", "x.edasim"]);
    fs::write(root.join(".git/info/exclude"), "x.edasim\n").unwrap();
    fs::write(&x, "private").unwrap();
    let repo = Repo::new(&p);
    let review = repo.status(e.snapshot()).unwrap();
    assert_eq!(review.files["x.edasim"], "D ");
    assert!(
        repo.run(
            Action::Commit("remove".into()),
            &mut e,
            &review.stamp,
            false,
            Origin::Desktop
        )
        .is_err()
    );
    assert_eq!(git(root, &["rev-parse", "HEAD"]), first.head);
    assert_eq!(fs::read_to_string(x).unwrap(), "private");
    assert_eq!(
        git(root, &["diff", "--cached", "--name-status"]),
        "D\tx.edasim"
    );
}

#[test]
fn push_preserves_literal_destination_and_branch_when_tag_shares_name() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let p = setup(root);
    let mut e = Engine::new(load_project(&p).unwrap());
    let first = run(&p, &mut e, Action::Commit("base".into())).status;
    run(&p, &mut e, Action::Tag("main".into()));
    let parent = tempfile::tempdir().unwrap();
    let bare = parent.path().join("Local #2");
    fs::create_dir(&bare).unwrap();
    git(&bare, &["init", "--bare", "-b", "main"]);
    git(root, &["remote", "add", "origin", bare.to_str().unwrap()]);
    let status = Repo::new(&p).status(e.snapshot()).unwrap();
    assert_eq!(status.push_targets["origin"], bare.to_str().unwrap());
    assert_eq!(status.branch, "main");
    assert_eq!(status.branches, ["main"]);
    run(&p, &mut e, Action::Push("origin".into()));
    assert_eq!(
        git(&bare, &["for-each-ref", "--format=%(refname)"]),
        "refs/heads/main"
    );
    assert_eq!(git(&bare, &["rev-parse", "HEAD"]), first.head);
}

#[test]
fn pull_checks_live_branch_before_integrating_reviewed_commit() {
    reviewed_pull(true);
}

#[test]
fn pull_overrides_squash_and_verifies_head() {
    reviewed_pull(false);
}

fn reviewed_pull(deleted: bool) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let p = setup(root);
    let mut e = Engine::new(load_project(&p).unwrap());
    let first = run(&p, &mut e, Action::Commit("base".into())).status;
    fs::write(root.join("x.edasim"), "updated").unwrap();
    let second = run(&p, &mut e, Action::Commit("setup".into())).status;
    let bare = tempfile::tempdir().unwrap();
    git(bare.path(), &["init", "--bare", "-b", "main"]);
    git(
        root,
        &["remote", "add", "origin", bare.path().to_str().unwrap()],
    );
    run(&p, &mut e, Action::Push("origin".into()));
    git(root, &["reset", "--hard", &first.head]);
    git(root, &["config", "branch.main.mergeoptions", "--squash"]);
    let review = run(&p, &mut e, Action::Fetch("origin".into())).status;
    if deleted {
        git(bare.path(), &["update-ref", "-d", "refs/heads/main"]);
    }
    let result = Repo::new(&p).run(
        Action::FastForward("origin".into()),
        &mut e,
        &review.stamp,
        false,
        Origin::Desktop,
    );
    if deleted {
        assert!(result.is_err());
        assert_eq!(git(root, &["rev-parse", "HEAD"]), first.head);
        assert!(!root.join("x.edasim").exists());
        let fetch = run(&p, &mut e, Action::Fetch("origin".into())).status;
        assert!(!fetch.remote_heads.contains_key("origin"));
    } else {
        assert_eq!(result.unwrap().status.head, second.head);
    }
    assert!(git(root, &["status", "--porcelain"]).is_empty());
}

#[test]
fn tagged_source_must_match_actual_attachment_bytes() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let p = setup(root);
    let mut state = load_project(&p).unwrap();
    state
        .manifest
        .attachments
        .insert(eda_model::Id::new_v4(), "notes.txt".into());
    state.manifest.sync_display_order();
    save_all(&p, &state).unwrap();
    let notes = root.join("notes.txt");
    fs::write(&notes, "original").unwrap();
    let mut e = Engine::new(load_project(&p).unwrap());
    run(&p, &mut e, Action::Commit("base".into()));
    run(&p, &mut e, Action::Tag("A".into()));
    git(root, &["update-index", "--assume-unchanged", "notes.txt"]);
    fs::write(notes, "external").unwrap();
    let repo = Repo::new(&p);
    let review = repo.status(e.snapshot()).unwrap();
    assert!(review.files.is_empty());
    let dest = root.join("release");
    assert!(
        repo.run(
            Action::Release {
                tag: "A".into(),
                destination: dest.clone()
            },
            &mut e,
            &review.stamp,
            false,
            Origin::Desktop
        )
        .is_err()
    );
    assert!(!dest.exists());
}

#[test]
fn release_after_undo_uses_the_unchanged_saved_revision() {
    use eda_engine::Command::{SetStack, Undo};
    let dir = tempfile::tempdir().unwrap();
    let path = setup(dir.path());
    let saved = load_project(&path).unwrap();
    let mut partial = saved.clone();
    partial.pcb.tracks.pop().unwrap();
    save_all(&path, &partial).unwrap();
    let mut e = Engine::new(partial);
    let first = run(&path, &mut e, Action::Commit("Incomplete board".into()))
        .status
        .head;
    save_all(&path, &saved).unwrap();
    let mut e = Engine::new(load_project(&path).unwrap());
    run(&path, &mut e, Action::Commit("Finish routing".into()));
    run(&path, &mut e, Action::Tag("A".into()));
    for restore in [false, true] {
        if restore {
            run(&path, &mut e, Action::Restore(first.clone()));
        } else {
            e.execute(
                e.revision(),
                SetStack {
                    stack: eda_model::stack::preset(4),
                },
            )
            .unwrap();
        }
        assert!(e.dirty_documents().contains(&saved.pcb.id));
        e.execute(
            e.revision(),
            Undo {
                transaction_id: e.undo_tip().unwrap(),
            },
        )
        .unwrap();
        assert!(e.dirty_documents().is_empty());
        assert_ne!(e.snapshot().pcb.revision, saved.pcb.revision);
        assert_eq!(e.saved_snapshot(), &saved);
    }
    // Saving the edit before undo must also permit release from the tag.
    let board = dir.path().join("power_io.edapcb");
    let original = fs::read(&board).unwrap();
    e.execute(
        e.revision(),
        SetStack {
            stack: eda_model::stack::preset(4),
        },
    )
    .unwrap();
    e.publish_documents(&path, &[saved.pcb.id], true, false)
        .unwrap();
    assert_ne!(fs::read(&board).unwrap(), original);
    e.execute(
        e.revision(),
        Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    e.publish_documents(&path, &[saved.pcb.id], false, false)
        .unwrap();
    assert_eq!(fs::read(&board).unwrap(), original);
    assert_eq!(e.saved_snapshot(), &saved);
    assert_ne!(e.snapshot().pcb.revision, saved.pcb.revision);
    let destination = dir.path().join("release");
    run(
        &path,
        &mut e,
        Action::Release {
            tag: "A".into(),
            destination: destination.clone(),
        },
    );
    assert_eq!(
        load_project(&destination.join("Source/Power IO.edaproj")).unwrap(),
        saved
    );
}

#[test]
fn tagged_release_checks_batch_completeness_even_with_a_flat_job() {
    let root = tempfile::tempdir().unwrap();
    let path = setup(root.path());
    let mut state = load_project(&path).unwrap();
    assert!(state.output_job.layout.is_none());
    state
        .pcb
        .board
        .routing
        .checker
        .disabled
        .insert("DRC_TRACK_WIDTH".into());
    save_all(&path, &state).unwrap();
    let mut engine = Engine::new(load_project(&path).unwrap());
    run(&path, &mut engine, Action::Commit("Incomplete".into()));
    run(&path, &mut engine, Action::Tag("A".into()));
    let repo = Repo::new(&path);
    let stamp = repo.status(engine.snapshot()).unwrap().stamp;
    let dest = root.path().join("delivery");
    let result = repo.run(
        Action::Release {
            tag: "A".into(),
            destination: dest.clone(),
        },
        &mut engine,
        &stamp,
        false,
        Origin::Desktop,
    );
    let err = result.err().expect("required DRC").to_string();
    assert!(
        err.contains("incomplete DRC") && err.contains("DRC_TRACK_WIDTH"),
        "{err}"
    );
    assert!(!dest.exists());
}
