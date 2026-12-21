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
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let mut state = load_project(&src).unwrap();
    use eda_model::project::AssemblyOutput::{BillOfMaterials, PickPlace};
    state.output_job.set_assembly_enabled(BillOfMaterials, true);
    state.output_job.set_assembly_enabled(PickPlace, true);
    let path = dir.join("Power IO.edaproj");
    save_all(&path, &state).unwrap();
    Repo::new(&path).init().unwrap();
    git(dir, &["config", "user.name", "Copperfold Test"]);
    git(dir, &["config", "user.email", "test@example.invalid"]);
    git(dir, &["config", "commit.gpgsign", "false"]);
    path
}
fn run(p: &Path, engine: &mut Engine, a: Action) -> Report {
    let r = Repo::new(p);
    let stamp = r.status(engine.snapshot()).unwrap().stamp;
    r.run(a, engine, &stamp, false, Origin::Desktop).unwrap()
}
#[test]
fn scoped_commits_history_restore_and_release() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-b", "main"]);
    let folder = root.join("design with spaces");
    let p = setup(&folder);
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
    git(root.path(), &["init", "-b", "main"]);
    let dir = root.path().join("nested project");
    let p = setup(&dir);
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
