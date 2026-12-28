use super::*;
use crate::outputs::Edit::*;
use G::*;
use eda_format::project_io::{load_project, save_all};
use std::io::Read;

fn setup() -> (tempfile::TempDir, PathBuf, ProjectState, Config) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("design.edaproj");
    let s = load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    save_all(&path, &s).unwrap();
    let config = Config {
        destination: root.path().join("delivery"),
        zip: false,
        sources: "Sources".into(),
        sets: vec![DataSet {
            kind: Kind::Fabrication,
            child: "Fab".into(),
            variant: None,
            jobs: vec![s.output_job.id],
        }],
    };
    (root, path, s, config)
}
fn apply(s: &mut ProjectState, edits: impl IntoIterator<Item = outputs::Edit>) {
    for edit in edits {
        outputs::edit(s, edit).unwrap();
    }
}
fn stage(s: &ProjectState, path: &Path, c: &Config) -> Result<Prepared> {
    prepare(
        s,
        path,
        ProjectRevision::new_session(),
        c.clone(),
        false,
        |_| Ok(()),
    )
}
fn error(s: &ProjectState, path: &Path, c: &Config) -> String {
    format!("{:#}", stage(s, path, c).err().expect("expected refusal"))
}
#[test]
fn reproducible_cross_session_tree_and_zip() -> Result<()> {
    let (root, path, s, mut config) = setup();
    let a = stage(&s, &path, &config)?;
    let expected = a.files.clone();
    let r = a.revision;
    assert!(a.verify(&s, &path, r.next()).is_err());
    assert!(!a.publish(&s, &path, r)?.bypass);
    assert_eq!(
        load_project(&config.destination.join("Sources/design.edaproj"))?,
        s
    );
    for (name, bytes) in &expected {
        assert_eq!(&fs::read(config.destination.join(name))?, bytes)
    }
    config.zip = true;
    let mut packs = vec![];
    for filename in ["a.zip", "b.zip"] {
        config.destination = root.path().join(filename);
        let rev = ProjectRevision::new_session();
        let b = prepare(&s, &path, rev, config.clone(), true, |_| Ok(()))?;
        assert_eq!(b.files, expected);
        assert!(b.publish(&s, &path, rev)?.bypass);
        let mut zip = zip::ZipArchive::new(fs::File::open(&config.destination)?)?;
        assert_eq!(zip.len(), expected.len());
        for (name, bytes) in &expected {
            let mut file = zip.by_name(name)?;
            let mut data = vec![];
            file.read_to_end(&mut data)?;
            assert_eq!(bytes, &data);
        }
        packs.push(fs::read(&config.destination)?);
    }
    assert_eq!(packs[0], packs[1]);
    Ok(())
}
#[test]
fn direct_and_managed_copies_tampering_and_manual_only() -> Result<()> {
    let (root, path, mut s, c) = setup();
    let n = "docs/assembly.txt";
    fs::create_dir(root.path().join("docs"))?;
    fs::write(root.path().join(n), "drawing")?;
    fs::write(root.path().join("docs/private.txt"), "private")?;
    apply(
        &mut s,
        [
            Add {
                generator: CopyFiles,
            },
            ConfigureCopies {
                files: vec![n.into()],
            },
            SetLinks {
                links: vec![CopyFiles],
            },
            ManageFolder {
                release_managed: false,
            },
        ],
    );
    save_all(&path, &s)?;
    assert_eq!(load_project(&path)?, s);
    assert!(error(&s, &path, &c).contains("no enabled release output"));
    let out = root.path().join("direct");
    let m = direct(&s, &path, ProjectRevision::new_session(), &out)?;
    assert!(m.files[0].inspect(&out)?.matches_manifest);
    apply(
        &mut s,
        [ManageFolder {
            release_managed: true,
        }],
    );
    save_all(&path, &s)?;
    let mut a = stage(&s, &path, &c)?;
    assert_eq!(a.view("Fab/docs/assembly.txt")?, "drawing");
    assert_eq!(a.report.inventory["copies"], json!([n]));
    assert_eq!(a.view("Sources/docs/assembly.txt")?, "drawing");
    assert!(a.view("Sources/docs/private.txt").is_err());
    let mut copy = c.clone();
    copy.destination = root.path().join("portable/delivery");
    let portable = stage(&s, &path, &copy)?;
    let rev = portable.revision;
    portable.publish(&s, &path, rev)?;
    let reopened = copy.destination.join("Sources/design.edaproj");
    assert_eq!(
        stage(&load_project(&reopened)?, &reopened, &c)?.files,
        a.files
    );
    let r = a.revision;
    a.files.insert("extra".into(), vec![]);
    assert!(a.verify(&s, &path, r).is_err());
    a.files.remove("extra");
    a.files.get_mut("Fab/docs/assembly.txt").unwrap().clear();
    assert!(a.publish(&s, &path, r).is_err());
    let a = stage(&s, &path, &c)?;
    let r = a.revision;
    fs::write(root.path().join(n), "modified")?;
    assert!(a.publish(&s, &path, r).is_err());
    fs::remove_file(root.path().join(n))?;
    assert!(error(&s, &path, &c).contains(n));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&path, root.path().join(n))?;
        assert!(stage(&s, &path, &c).is_err());
    }
    assert!(!c.destination.exists());
    Ok(())
}
#[test]
fn assigned_checks_run_before_generation_even_unlinked() -> Result<()> {
    let (_root, path, mut s, mut c) = setup();
    s.pcb.tracks.clear();
    s.schematic.components[0].designator = "R?".into();
    apply(
        &mut s,
        [
            SetLinks { links: vec![] },
            Add { generator: Erc },
            AddJob {
                name: "Reports".into(),
            },
            Add { generator: Bom },
            SetLinks { links: vec![Bom] },
        ],
    );
    let reports = outputs::profile(&s).id;
    save_all(&path, &s)?;
    assert!(error(&s, &path, &c).contains("no enabled release output"));
    c.sets[0].jobs.push(reports);
    let mut generated = false;
    let err = prepare(
        &s,
        &path,
        ProjectRevision::new_session(),
        c.clone(),
        false,
        |m| {
            generated |= m.starts_with("Generate");
            Ok(())
        },
    )
    .err()
    .unwrap()
    .to_string();
    assert!(!generated);
    assert!(
        err.contains("ERC_UNANNOTATED") && err.contains("DRC_"),
        "{err}"
    );
    c.sets[0].jobs.remove(0);
    assert_eq!(
        stage(&s, &path, &c)?.report.inventory["validation"],
        "unchecked"
    );
    apply(
        &mut s,
        [
            Add { generator: Drc },
            ManageFolder {
                release_managed: false,
            },
            AddFolder {
                name: "Output".into(),
                child: "Output".into(),
            },
            SetLinks { links: vec![Bom] },
        ],
    );
    save_all(&path, &s)?;
    assert!(error(&s, &path, &c).contains("DRC_"));
    apply(&mut s, [Remove { generator: Drc }]);
    save_all(&path, &s)?;
    assert_eq!(
        stage(&s, &path, &c)?.report.inventory["validation"],
        "unchecked"
    );
    Ok(())
}
#[test]
fn no_source_unsafe_names_duplicate_destinations_and_cancel() -> Result<()> {
    let (_root, path, mut s, mut c) = setup();
    for name in [
        "",
        "../a",
        ".git/HEAD",
        ".eda/stuff",
        "LPT1..txt",
        "COM¹.txt",
        "foo.",
        "output_manifest.json",
        "CON .file",
        "a//b",
        "a\\b",
        "A:src",
        "*.txt",
        "outputs/work",
        "a~1",
        "abc\0d",
    ] {
        assert!(check_copies(&[name.into()]).is_err(), "{name}");
    }
    for name in ["", "[Unknown]", "Fab", "fab", "Fab/sub", "release.json"] {
        c.sources = name.into();
        assert!(stage(&s, &path, &c).is_err());
    }
    c.sources = "Sources".into();
    let mut source_only = c.clone();
    source_only.sets.clear();
    assert_eq!(
        stage(&s, &path, &source_only)?.report.inventory["validation"],
        "unchecked"
    );
    let staged = stage(&s, &path, &c)?;
    let r = staged.revision;
    fs::create_dir(&c.destination)?;
    assert!(staged.publish(&s, &path, r).is_err());
    fs::remove_dir(&c.destination)?;
    apply(
        &mut s,
        [DuplicateJob {
            name: "Repeat".into(),
        }],
    );
    c.sets[0].jobs.push(outputs::profile(&s).id);
    save_all(&path, &s)?;
    assert!(error(&s, &path, &c).contains("Duplicate output"));
    let result = prepare(
        &s,
        &path,
        ProjectRevision::new_session(),
        c.clone(),
        true,
        |msg| {
            ensure!(!msg.starts_with("Generate"), "Stop");
            Ok(())
        },
    );
    assert_eq!(result.err().unwrap().to_string(), "Stop");
    assert!(!c.destination.exists());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(_root.path(), _root.path().join("link"))?;
        c.destination = _root.path().join("link/sub");
        assert!(error(&s, &path, &c).contains("symbolic"));
    }
    Ok(())
}
#[test]
fn git_scope_head_and_index() -> Result<()> {
    let (root, path, s, c) = setup();
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(root.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    // Repo::init alone may reuse a worktree containing TMPDIR.
    git(&["init", "-b", "main"]);
    let top = git(&["rev-parse", "--show-toplevel"]);
    assert_eq!(fs::canonicalize(top.trim())?, root.path().canonicalize()?);
    crate::vcs::Repo::new(&path).init()?;
    git(&["config", "--local", "core.autocrlf", "true"]);
    assert!(stage(&s, &path, &c).is_err());
    let setup_path = root.path().join("board.edasim");
    fs::write(
        &setup_path,
        include_bytes!("../../../../fixtures/simulation/power-io-bypass.edasim"),
    )?;
    git(&["add", "."]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.invalid",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-m",
        "Initial",
    ]);
    fs::write(root.path().join("unrelated"), "unrelated")?;
    git(&["add", "unrelated"]);
    let a = stage(&s, &path, &c)?;
    assert!(a.files.contains_key("Sources/board.edasim"));
    fs::remove_file(&setup_path)?;
    assert!(a.verify(&s, &path, a.revision).is_err());
    assert!(error(&s, &path, &c).contains("board.edasim"));
    git(&["add", "board.edasim"]);
    assert!(error(&s, &path, &c).contains("board.edasim"));
    git(&["restore", "--staged", "--worktree", "board.edasim"]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        git(&["config", "--local", "core.filemode", "true"]);
        let mut mode = fs::metadata(&setup_path)?.permissions();
        mode.set_mode(mode.mode() ^ 0o100);
        fs::set_permissions(&setup_path, mode)?;
        assert!(stage(&s, &path, &c).is_err());
        git(&["config", "--local", "core.filemode", "false"]);
        stage(&s, &path, &c)?;
        git(&["config", "--local", "core.filemode", "true"]);
        git(&["add", "board.edasim"]);
        assert!(error(&s, &path, &c).contains("staged"));
        git(&["restore", "--staged", "--worktree", "board.edasim"]);
    }
    git(&["switch", "-c", "other"]);
    assert!(a.verify(&s, &path, a.revision).is_err());
    let a = stage(&s, &path, &c)?;
    let saved = fs::read(&path)?;
    fs::write(&path, "dirty")?;
    git(&["add", "design.edaproj"]);
    fs::write(&path, saved)?;
    assert!(a.verify(&s, &path, a.revision).is_err());
    assert!(error(&s, &path, &c).contains("staged"));
    Ok(())
}

#[test]
fn per_set_population_overrides_separate_rows_and_rejects_mismatched_drawings() -> Result<()> {
    use eda_model::project::{AssemblyVariant, PartVariation};
    let (_root, path, mut s, mut c) = setup();
    let v = Id::new_v4();
    let part = s
        .schematic
        .components
        .iter()
        .find(|p| p.designator == "R1")
        .unwrap()
        .physical_id();
    s.manifest.variants.insert(
        v,
        AssemblyVariant {
            name: "B".into(),
            description: String::new(),
            vary_paste: true,
            parts: BTreeMap::from([(
                part,
                PartVariation {
                    parameters: Default::default(),
                    binding: None,
                    refit: false,
                    not_fitted: true,
                    comment: None,
                    alternate: None,
                },
            )]),
        },
    );
    s.output_job.gerber_layers.push("top_paste".into());
    apply(
        &mut s,
        [
            Add { generator: Bom },
            Add {
                generator: PickPlace,
            },
            SetSeparate { separate: true },
            SetPopulation {
                generator: Gerber,
                variant_id: Some(v),
            },
            SetPopulation {
                generator: PickPlace,
                variant_id: Some(v),
            },
            SetLinks {
                links: vec![Bom, PickPlace, Gerber],
            },
        ],
    );
    save_all(&path, &s)?;
    c.sets.push(DataSet {
        kind: Kind::Assembly,
        variant: Some(v),
        child: "Assembly [VariantName]".into(),
        jobs: c.sets[0].jobs.clone(),
    });
    let a = stage(&s, &path, &c)?;
    assert!(a.view("Fab/pick-place.csv")?.contains("R1,"));
    assert!(!a.view("Assembly B/pick-place.csv")?.contains("R1,"));
    for file in ["top_paste.gbr", "bill-of-materials.csv"] {
        assert_ne!(
            a.files[&format!("Fab/{file}")],
            a.files[&format!("Assembly B/{file}")]
        );
    }
    assert_eq!(load_project(&path)?, s);
    let mut b = publishing::Book::read(&s)?;
    b.documents.push(publishing::Drawing::standard(&s));
    publishing::set_book(&mut s, json!(b))?;
    apply(
        &mut s,
        [
            AddPdf {
                name: "Drawing".into(),
                child: "Book".into(),
                settings: Default::default(),
            },
            Add {
                generator: Draftsman,
            },
            SetLinks {
                links: vec![Draftsman],
            },
        ],
    );
    save_all(&path, &s)?;
    assert!(error(&s, &path, &c).contains("different variant"));
    Ok(())
}

#[test]
fn fabrication_requires_all_foils_in_each_linked_job() -> Result<()> {
    let (_root, path, mut s, mut config) = setup();
    s.pcb.board.stack = eda_model::stack::preset(4);
    s.pcb.board.copper_layers = 4;
    apply(
        &mut s,
        [DuplicateJob {
            name: "Complete".into(),
        }],
    );
    s.output_job
        .gerber_layers
        .extend(["inner_1_copper".into(), "inner_2_copper".into()]);
    config.sets[0].jobs.push(outputs::profile(&s).id);
    save_all(&path, &s)?;
    assert!(error(&s, &path, &config).contains("every copper layer"));
    let (_root, path, mut s, mut config) = setup();
    s.output_job.gerber_layers = vec!["top_copper".into()];
    save_all(&path, &s)?;
    config.sets[0].kind = Kind::Custom;
    stage(&s, &path, &config)?;
    config.sets[0].kind = Kind::Fabrication;
    apply(&mut s, [SetLinks { links: vec![Drill] }]);
    save_all(&path, &s)?;
    stage(&s, &path, &config)?;
    apply(
        &mut s,
        [
            DuplicateFolder {
                child: "Inspection".into(),
                name: "Inspection".into(),
            },
            SetLinks {
                links: vec![Gerber],
            },
            ManageFolder {
                release_managed: false,
            },
        ],
    );
    save_all(&path, &s)?;
    stage(&s, &path, &config)?;
    Ok(())
}

#[test]
fn unresolved_virtual_part_blocks_physical_outputs_even_with_bypass() -> Result<()> {
    use crate::commands::{Command, Coordinate, apply};
    use crate::simulation::virtual_parts;
    let (root, path, mut s, config) = setup();
    let (symbol, value) = virtual_parts::generic("Diode")?;
    let place = Command::AddComponent {
        catalog_part: None,
        package_id: None,
        mirrored: false,
        cut_wire: None,
        footprint_id: None,
        sheet_id: s.schematic.sheets[0].id,
        symbol_id: symbol.id,
        position: Coordinate {
            x: "0".into(),
            y: "0".into(),
            unit: eda_model::Unit::Native,
        },
        rotation: 0,
        designator: "D900".into(),
        value,
    };
    let baseline = s.pcb.clone();
    apply(
        &mut s,
        Command::PutSimulationSymbol {
            symbol: Box::new(symbol),
            placement: Some(Box::new(place)),
        },
    )?;
    save_all(&path, &s)?;
    s = load_project(&path)?;
    let revision = ProjectRevision::new_session();
    let dest = root.path().join("direct");
    assert!(
        direct(&s, &path, revision, &dest)
            .unwrap_err()
            .to_string()
            .contains("D900")
    );
    assert!(!dest.exists());
    assert!(
        crate::assembly::bom_for(&s, None, true)
            .iter()
            .all(|line| !line.designators.contains(&"D900".into()))
    );
    for bypass in [false, true] {
        let error = prepare(&s, &path, revision, config.clone(), bypass, |_| Ok(()))
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("D900") && error.contains("replace"));
    }
    assert!(crate::eco::propose(&s, revision).pending_count().is_err());
    let component_id = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "D900")
        .unwrap()
        .id;
    let footprint_id = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "D2")
        .unwrap()
        .footprint_id
        .unwrap();
    let replace = |pads| Command::ReplaceVirtual {
        component_id,
        footprint_id,
        pads,
    };
    assert!(apply(&mut s, replace(vec!["1".into(), "1".into()])).is_err());
    apply(&mut s, replace(vec!["2".into(), "1".into()]))?;
    let (_, targets) = crate::simulation::schematic_targets(&s);
    assert_eq!(targets.models["D900"][0].pin_hints["A"], "2");
    assert!(virtual_parts::blocker(&s).is_none());
    assert_eq!(s.pcb, baseline);
    Ok(())
}

#[test]
fn release_checks_nonprimary_job_and_keeps_its_file_identity() -> Result<()> {
    let (_root, path, s, mut config) = setup();
    let mut engine = crate::Engine::new(s);
    let id = engine
        .add_document(
            &path,
            eda_model::DocumentKind::OutputJob,
            Some("Assembly"),
            None,
        )?
        .id;
    engine.resolve_pending(&path, &[id], &[], &Default::default())?;
    let mut s = load_project(&path)?;
    s.with_job(id, |view| {
        apply(
            view,
            [Add { generator: Bom }, SetLinks { links: vec![Bom] }],
        )
    })
    .unwrap();
    let p = outputs::profile_for(&s, s.job(id).unwrap());
    config.sets[0].jobs.push(p.id);
    save_all(&path, &s)?;
    let planned = stage(&s, &path, &config)?;
    let row = planned.report.inventory["outputs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["job_file"]["id"] == id.to_string())
        .unwrap();
    assert_eq!(row["job_file"]["path"], "Assembly.cfoutjob");
    assert_eq!(row["id"], p.id.to_string());
    assert!(planned.files.contains_key("Sources/Assembly.cfoutjob"));
    assert!(planned.files.contains_key("Fab/PDF.pdf"));
    s.with_job(id, |view| {
        apply(
            view,
            [RenameJob {
                name: "Revised".into(),
            }],
        )
    })
    .unwrap();
    save_all(&path, &s)?;
    assert!(planned.verify(&s, &path, planned.revision).is_err());
    assert!(!config.destination.exists());
    s.with_job(id, |view| {
        apply(
            view,
            [ChangePdf {
                name: "Body".into(),
                child: String::new(),
                settings: eda_model::outputs::PdfSettings {
                    filename: "one.pdf".into(),
                    ..Default::default()
                },
            }],
        )
    })
    .unwrap();
    s.output_job.layout = Some(eda_model::outputs::Layout {
        active: outputs::profile(&s),
        inactive: vec![],
    });
    apply(
        &mut s,
        [
            AddPdf {
                name: "Second".into(),
                child: String::new(),
                settings: eda_model::outputs::PdfSettings {
                    filename: "one.pdf".into(),
                    ..Default::default()
                },
            },
            Add { generator: Bom },
            SetLinks { links: vec![Bom] },
        ],
    );
    save_all(&path, &s)?;
    assert!(error(&s, &path, &config).contains("Duplicate output"));
    assert!(!config.destination.exists());
    Ok(())
}

#[test]
fn recipe_rebuilds_after_move_and_preserves_validation_policy() -> Result<()> {
    let (root, path, mut s, mut c) = setup();
    c.sources = "Snapshot/[ProjectName]".into();
    c.sets[0].child = "Data/[VariantName]".into();
    s.pcb.board.routing.checker.health = true;
    save_all(&path, &s)?;
    let a = stage(&s, &path, &c)?;
    let rev = a.revision;
    let first = a.publish(&s, &path, rev)?;
    let inventory: Value = serde_json::from_slice(&fs::read(c.destination.join("release.json"))?)?;
    assert_eq!(inventory["manifest"], "design.edaproj");
    assert_eq!(inventory["revision"], s.manifest.revision);
    assert_eq!(inventory["recipe"]["sources"], c.sources);
    let report: Value =
        serde_json::from_slice(&fs::read(c.destination.join("Data/Base/drc.json"))?)?;
    assert_eq!(report["policy"], inventory["checks"][1]["policy"]);
    assert_eq!(report["policy"]["controls"]["DRC_TRACK_WIDTH"], "Enabled");
    assert_eq!(report["policy"]["pcb_health"]["count"], 0);
    assert_eq!(inventory["checks"][0]["status"], "unchecked");
    let moved = tempfile::tempdir()?;
    fs::rename(
        c.destination.join(inventory["sources"].as_str().unwrap()),
        moved.path().join("Recovered"),
    )?;
    drop(root);
    let path = moved
        .path()
        .join("Recovered")
        .join(inventory["manifest"].as_str().unwrap());
    let mut recipe = inventory["recipe"].clone();
    recipe["destination"] = json!(moved.path().join("again.zip"));
    recipe["zip"] = json!(true);
    let rev = ProjectRevision::new_session();
    let s = load_project(&path)?;
    let second = prepare(
        &s,
        &path,
        rev,
        serde_json::from_value(recipe)?,
        true,
        |_| Ok(()),
    )?
    .publish(&s, &path, rev)?;
    assert_eq!(first.inventory, second.inventory);
    assert_eq!(first.payload_sha256, second.payload_sha256);
    assert_ne!(first.digest, second.digest);
    Ok(())
}

#[test]
fn appended_members_match_disk_without_ignoring_display_or_content_changes() -> Result<()> {
    let (_root, path, mut s, c) = setup();
    s.manifest.documents.reverse();
    stage(&s, &path, &c)?;
    s.manifest.display_order = s.manifest.documents.iter().map(|d| d.id).collect();
    assert!(error(&s, &path, &c).contains("differs from disk"));
    Ok(())
}

#[test]
fn missing_optional_model_is_disclosed_and_required_isometric_model_blocks() -> Result<()> {
    let (_root, path, mut s, c) = setup();
    let fp = s.pcb.components[0].footprint_id;
    let f = s
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == fp)
        .unwrap();
    f.details.step = Some(eda_model::schematic::StepModel {
        name: "Missing.step".into(),
        missing: true,
        placement: "(offset (xyz 0 0 1.6))(scale (xyz 1 1 1))(rotate (xyz 0 0 0))".into(),
        ..Default::default()
    });
    save_all(&path, &s)?;
    let a = stage(&s, &path, &c)?;
    assert!(
        a.report.inventory["warnings"]
            .to_string()
            .contains("placeholder only")
    );
    let mut b = publishing::Book::read(&s)?;
    let mut d = publishing::Drawing::new(&s, "Assembly");
    d.sheets[0].items.push(publishing::Object::new(
        publishing::Kind::Isometric,
        [20., 20.],
    ));
    b.documents.push(d);
    b.drawing_pdf = true;
    publishing::set_book(&mut s, json!(b))?;
    let failure = check_drawing_models(&s, &outputs::profile(&s), &[Pdf], None)
        .unwrap_err()
        .to_string();
    assert!(failure.contains("repair missing"), "{failure}");
    s.footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == fp)
        .unwrap()
        .details
        .step
        .as_mut()
        .unwrap()
        .missing = false;
    assert!(check_source_assets(&s, std::iter::empty()).is_err());
    Ok(())
}

#[test]
fn prior_delivery_remains_immutable_even_if_inventory_appears_during_review() -> Result<()> {
    let (root, path, s, c) = setup();
    let first = stage(&s, &path, &c)?;
    let expected = first.files.clone();
    let revision = first.revision;
    first.publish(&s, &path, revision)?;
    for bypass in [false, true] {
        for zip in [false, true] {
            let nested = Config {
                zip,
                destination: c.destination.join("Sources/more/replacement.zip"),
                ..c.clone()
            };
            let rev = ProjectRevision::new_session();
            let err = prepare(&s, &path, rev, nested, bypass, |_| Ok(()))
                .err()
                .expect("nested destination")
                .to_string();
            assert!(err.contains("existing release"), "{err}");
            paths::verify_tree(&c.destination, &expected)?;

            let later = root.path().join(format!("later-{bypass}-{zip}"));
            fs::create_dir_all(later.join("Sources"))?;
            let config = Config {
                zip,
                destination: later.join("Sources/replacement.zip"),
                ..c.clone()
            };
            let staged = prepare(&s, &path, rev, config.clone(), bypass, |_| Ok(()))?;
            fs::write(later.join("release.json"), "existing")?;
            assert!(staged.publish(&s, &path, rev).is_err());
            assert!(!config.destination.exists());
            assert_eq!(fs::read_to_string(later.join("release.json"))?, "existing");
        }
    }
    Ok(())
}
