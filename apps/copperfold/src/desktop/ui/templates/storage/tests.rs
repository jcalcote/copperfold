use super::*;
use eda_engine::{eco, fixture};
use eda_model::ProjectRevision;
use project_io::{load_project, save_all};

fn source(root: &Path, sub: &str, state: &ProjectState) -> PathBuf {
    let dir = root.join(sub);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Source.edaproj");
    save_all(&path, state).unwrap();
    path
}
fn entry(path: &Path) -> Entry {
    Entry::read(path.into(), &mut { MAX_BYTES }).unwrap()
}
fn preview(path: &Path) -> Preview {
    Preview::load(entry(path)).unwrap()
}

#[test]
fn tagged_and_hierarchical_projects_keep_design_and_independent_saves() -> Result<()> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut sources = vec![
        fixtures.join("power_io_hierarchical"),
        fixtures.join("power_io_routed"),
    ];
    if let Some(path) = std::env::var_os("COPPERFOLD_TEST_TAGGED_POWER_IO") {
        sources.push(path.into());
    }
    for fixture in sources {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let dir = root.join("Templates/Source");
        fs::create_dir_all(&dir)?;
        for f in fs::read_dir(fixture)? {
            let f = f?;
            if f.file_type()?.is_file() {
                fs::copy(f.path(), dir.join(f.file_name()))?;
            }
        }
        let path = dir.join("power_io.edaproj");
        let original = load_project(&path)?;
        let p = preview(&path);
        let a = root.join("A/A.edaproj");
        let b = root.join("B/B.edaproj");
        p.copy(&a, Some(("A", &[])), |_| Ok(()))?;
        p.copy(&b, Some(("B", &[])), |_| Ok(()))?;
        let mut first = load_project(&a)?;
        let second = load_project(&b)?;
        assert_ne!(first.manifest.id, second.manifest.id);
        assert_ne!(first.manifest.id, original.manifest.id);
        assert_eq!(first.schematic, original.schematic);
        assert_eq!(first.pcb.tracks, original.pcb.tracks);
        assert_eq!(first.pcb.nets, original.pcb.nets);
        assert_eq!(first.pcb.pads, original.pcb.pads);
        assert_eq!(first.output_job, original.output_job);
        let rows = |s| eco::propose(s, ProjectRevision::new_session()).rows.len();
        assert_eq!(rows(&first), rows(&original));
        let locks = [&a, &b, &path].map(|p| eda_session::owner::lock_project(p).unwrap());
        first.schematic.sheets[0].name = "Edited".into();
        first.schematic.revision += 1;
        first.output_job.name = "Edited".into();
        first.output_job.revision += 1;
        save_all(&a, &first)?;
        drop(locks);
        assert_eq!(load_project(&path)?, original);
        drop(p);
        fs::rename(dir, root.join("Moved"))?;
        assert_eq!(load_project(&a)?, first);
        assert_eq!(load_project(&b)?, second);
    }
    Ok(())
}
#[test]
fn add_and_reuse_expand_only_document_basenames_and_bind_rules() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let mut state = fixture::empty_project("Example");
    let parameters = [Parameter {
        name: "Title".into(),
        value: "[ProjectName]".into(),
    }];
    state.manifest.set_parameters(&parameters).unwrap();
    state.manifest.extensions.insert(
        "extension.foreign".into(),
        BTreeMap::from([("note".into(), "\"[ProjectName]\"".into())]),
    );
    let path = source(root, "Source", &state);
    let dir = path.parent().unwrap();
    fs::create_dir(dir.join("[ProjectName]"))?;
    let nested = "[ProjectName]/A[ProjectName]_[ProjectName].edasch";
    let d = state
        .manifest
        .documents
        .iter_mut()
        .find(|d| d.kind == DocumentKind::Schematic)
        .unwrap();
    fs::rename(dir.join(&d.path), dir.join(nested))?;
    d.path = nested.into();
    let mut active = eda_engine::outputs::profile(&state);
    active.copies = vec![nested.into(), "reference.pdf".into()];
    state.output_job.layout = Some(eda_model::outputs::Layout {
        active,
        inactive: vec![],
    });
    fs::write(&path, manifest::write_project(&state.manifest)?)?;
    fs::write(
        dir.join("fabrication.cfoutjob"),
        manifest::write_output_job(&state.output_job)?,
    )?;
    for n in [
        "notes.md",
        "reference.pdf",
        "secret.json",
        "build.sh",
        ".env",
        "other.lock",
    ] {
        fs::write(dir.join(n), "[ProjectName]")?;
    }
    let mut p = preview(&path);
    assert_eq!(p.optional, BTreeSet::from(["notes.md".into()]));
    p.selected.insert("notes.md".into());
    let add = root.join("Templates/Sample/Example.edaproj");
    p.copy(&add, None, |_| Ok(()))?;
    assert!(add.parent().unwrap().join(nested).is_file());
    assert!(p.copy(&add, None, |_| Ok(())).is_err());
    let p = preview(&add);
    assert_eq!(p.parameters()?, parameters);
    let target = root.join("A/Filter.edaproj");
    p.copy(&target, Some(("X[ProjectName]", &[])), |_| Ok(()))?;
    let result = load_project(&target)?;
    let expected = "[ProjectName]/AX[ProjectName]_X[ProjectName].edasch";
    assert!(root.join("A").join(expected).exists());
    assert!(!root.join("A/notes.md").exists());
    assert_eq!(
        fs::read_to_string(root.join("A/reference.pdf"))?,
        "[ProjectName]"
    );
    assert!(result.manifest.parameters().unwrap().is_empty());
    assert!(result.manifest.extensions.contains_key("extension.foreign"));
    assert_eq!(result.output_job.layout.unwrap().active.copies[0], expected);
    for rule in result
        .manifest
        .constraints
        .iter()
        .chain(&result.pcb.applied_constraints)
    {
        if rule.scope_kind == "project" {
            assert_eq!(rule.scope_id, result.manifest.id);
        }
    }
    Ok(())
}
#[test]
fn mixed_batch_revalidates_owner_replacement_and_shared_directory() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let state = fixture::project_only("Same");
    let a = source(root, "A", &state);
    let b = source(root, "B", &state);
    fs::write(root.join("broken.edaproj"), "invalid")?;
    let catalog = discover(root);
    assert_eq!(catalog.entries.len(), 2);
    assert_eq!(catalog.messages.len(), 1);
    let owner = eda_session::owner::lock_project(&b)?;
    assert!(delete(&catalog.entries, || Ok(())).is_err());
    assert!(a.exists() && b.exists());
    drop(owner);
    let replacement = root.join("replacement");
    fs::copy(&b, &replacement)?;
    fs::remove_file(&b)?;
    fs::rename(replacement, &b)?;
    assert!(delete(&catalog.entries, || Ok(())).is_err());
    assert!(a.exists() && b.exists());
    let sibling = a.with_file_name("Other.edaproj");
    fs::copy(&a, &sibling)?;
    assert!(preview(&a).isolated().is_err());
    delete(&[entry(&a), entry(&b)], || Ok(()))?;
    assert_eq!(load_project(&sibling)?, state);
    assert!(!a.exists() && !b.exists());
    Ok(())
}
#[test]
fn reject_changed_active_interrupted_and_nested_sources_without_publication() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let path = source(root, "Source", &fixture::project_only("Partial"));
    let p = preview(&path);
    let target = root.join("New/Copy.edaproj");
    let lock = eda_session::owner::lock_project(&path)?;
    assert!(p.copy(&target, None, |_| Ok(())).is_err());
    drop(lock);
    assert!(
        p.copy(&root.join("Source/Nested/Copy.edaproj"), None, |_| Ok(()))
            .is_err()
    );
    let intent = root.join("Source/.eda/save-all.intent");
    fs::write(&intent, "{}")?;
    assert!(p.copy(&target, None, |_| Ok(())).is_err());
    fs::remove_file(intent)?;
    assert!(
        p.copy(&target, None, |_| {
            fs::write(&path, "replacement")?;
            Ok(())
        })
        .is_err()
    );
    assert!(!target.parent().unwrap().exists());
    assert_eq!(fs::read_dir(root)?.count(), 1);
    Ok(())
}

#[test]
fn preserves_drawing_freshness_and_checks_all_logical_jobs() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let mut state = fixture::empty_project("Full");
    for stale in [true, false] {
        let mut d = eda_engine::publishing::Drawing::new(&state, "[ProjectName]");
        if stale {
            d.source.clear();
        }
        state.drawings.insert(
            d.id,
            eda_model::project::DrawingFile {
                id: d.id,
                revision: 0,
                content: serde_json::to_value(&d)?,
            },
        );
        state.manifest.documents.push(eda_model::DocumentRef {
            id: d.id,
            kind: DocumentKind::Drawing,
            path: format!("D{stale}[ProjectName].edadwf"),
            format_version: 1,
        });
    }
    state.manifest.update_membership();
    let p = eda_engine::outputs::profile(&state);
    let mut second = p.clone();
    second.id = Id::new_v4();
    second.selected = Id::new_v4();
    second.folders[0].id = second.selected;
    let mut job = state.output_job.clone();
    job.name = "Second".into();
    state.output_job.layout = Some(eda_model::outputs::Layout {
        active: p,
        inactive: vec![(second, job)],
    });
    let src = source(root, "Source", &state);
    let path = root.join("Board/Board.edaproj");
    let p = preview(&src);
    p.copy(&path, Some(("Board", &[])), |_| Ok(()))?;
    let result = load_project(&path)?;
    assert_eq!(result.output_job, state.output_job);
    assert_eq!(release::jobs(&result).len(), 2);
    let book = eda_engine::publishing::Book::read(&result)?;
    assert_eq!(book.documents.len(), 2);
    for d in book.documents {
        assert_eq!(
            eda_engine::queries::document_get(&result, d.id),
            Some(serde_json::to_value(&result.drawings[&d.id])?)
        );
        assert_eq!(d.title, "[ProjectName]");
        assert_eq!(d.stale(&result), d.source.is_empty());
    }
    Ok(())
}

#[test]
fn reject_links_new_files_and_expansion_conflicts() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let mut state = fixture::empty_project("Example");
    state
        .manifest
        .documents
        .iter_mut()
        .find(|d| d.kind == DocumentKind::Schematic)
        .unwrap()
        .path = "[ProjectName].edasch".into();
    let src = source(root, "Source", &state);
    let p = preview(&src);
    let dest = root.join("Board/Board.edaproj");
    for name in ["CON", "LOST?", &"B".repeat(255)] {
        assert!(
            p.copy(&dest, Some((name, &[])), |_| Ok(())).is_err(),
            "{name}"
        );
    }
    assert!(
        p.copy(&dest, None, |_| {
            fs::write(root.join("Source/new.edasim"), "{}")?;
            Ok(())
        })
        .is_err()
    );
    fs::remove_file(root.join("Source/new.edasim"))?;
    #[cfg(unix)]
    {
        let doc = src.with_file_name("[ProjectName].edasch");
        use std::os::unix::fs::symlink;
        let moved = root.join("external.edasch");
        fs::rename(&doc, &moved)?;
        symlink(&moved, &doc)?;
        assert!(Preview::load(entry(&src)).is_err());
        fs::remove_file(&doc)?;
        fs::rename(moved, &doc)?;
        symlink(root.join("Source"), root.join("linked"))?;
        assert!(
            p.copy(&root.join("linked/Sub/Board.edaproj"), None, |_| Ok(()))
                .is_err()
        );
    }
    drop(p);
    let pcb = state
        .manifest
        .documents
        .iter_mut()
        .find(|d| d.kind == DocumentKind::Pcb)
        .unwrap();
    fs::rename(
        src.with_file_name(&pcb.path),
        src.with_file_name("board.edasch"),
    )?;
    pcb.path = "board.edasch".into();
    fs::write(&src, manifest::write_project(&state.manifest)?)?;
    let p = preview(&src);
    assert!(
        p.copy(&dest, Some(("Board", &[])), |_| Ok(()))
            .unwrap_err()
            .to_string()
            .contains("conflicting")
    );
    assert!(!dest.parent().unwrap().exists());
    Ok(())
}

#[test]
fn edit_checks_hidden_owners_and_links_independently_of_catalog_filters() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = source(tmp.path(), "Project", &fixture::empty_project("Source"));
    let p = preview(&path);
    p.isolated()?;
    for folder in ["", ".hidden", "outputs", "sub/.other"] {
        let dir = path.parent().unwrap().join(folder);
        fs::create_dir_all(&dir)?;
        let hidden = dir.join(".shared.EDAPROJ");
        fs::copy(&path, &hidden)?;
        assert_eq!(discover(tmp.path()).entries.len(), 1);
        assert!(p.isolated().is_err());
        fs::remove_file(hidden)?;
    }
    let outer = tmp.path().join(".outer.edaproj");
    fs::copy(&path, &outer)?;
    assert!(p.isolated().is_err());
    fs::remove_file(outer)?;
    p.isolated()?;
    #[cfg(unix)]
    {
        let link = path.with_file_name(".hidden").join("link");
        std::os::unix::fs::symlink(&path, &link)?;
        assert!(p.isolated().is_err());
    }
    Ok(())
}

#[test]
fn simulation_setup_requires_an_intact_embedded_definition() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let path = source(root, "Setup", &fixture::empty_project("Simulation"));
    let setup = path.with_file_name("bypass.edasim");
    let mut json: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/simulation/power-io-bypass.edasim"
    )))?;
    let mut assets =
        eda_engine::simulation::spice::discover("R.lib", ".subckt R a b\nR1 a b 1k\n.ends R\n")?;
    json["parts"][0]["model"] =
        serde_json::json!({"Spice":{"asset":assets.remove(0),"pins":["1","2"],"reviewed":true}});
    let valid = serde_json::to_vec(&json)?;
    for (field, value) in [
        ("sha256", "bad"),
        ("definition", "Missing"),
        ("contents", ""),
    ] {
        let mut bad = json.clone();
        bad["parts"][0]["model"]["Spice"]["asset"][field] = value.into();
        fs::write(&setup, serde_json::to_vec(&bad)?)?;
        let err = Preview::load(entry(&path))
            .err()
            .context("Damaged setup accepted")?;
        assert!(
            err.to_string().contains("Missing or damaged model"),
            "{err:#}"
        );
    }
    fs::write(&setup, &valid)?;
    let target = root.join("Copy/Copy.edaproj");
    preview(&path).copy(&target, None, |_| Ok(()))?;
    assert_eq!(fs::read(target.with_file_name("bypass.edasim"))?, valid);
    Ok(())
}

#[test]
fn project_template_keeps_constituent_active_bom() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let state = fixture::power_io();
    let path = source(temp.path(), "Example", &state);
    let mut engine = eda_engine::Engine::new(state);
    let doc = engine.add_bom(
        &path,
        "[ProjectName]-BOM",
        eda_model::bom::Settings {
            quantity: 125,
            ..Default::default()
        },
    )?;
    let target = temp.path().join("New/New.edaproj");
    preview(&path).copy(&target, Some(("New", &[])), |_| Ok(()))?;
    assert!(target.with_file_name("New-BOM.cfbom").is_file());
    let copy = load_project(&target)?.active_bom.unwrap();
    assert_eq!(copy.id, doc.id);
    assert_eq!(copy.settings.quantity, 125);
    Ok(())
}

#[test]
fn requirements_template_preserves_class_and_refuses_lossy_override() -> Result<()> {
    use eda_engine::requirements;
    let tmp = tempfile::tempdir()?;
    let mut s = fixture::power_io();
    s.manifest.set_workflow(true);
    let group = requirements::Group {
        name: "Power".into(),
        nets: requirements::nets(&s).into_keys().take(2).collect(),
        width: [None, Some(196850), None],
        ..Default::default()
    };
    let row = group.row(Id::new_v4(), false);
    s.manifest.constraints.push(row.clone());
    let path = source(tmp.path(), "Original", &s);
    let p = preview(&path);
    let target = tmp.path().join("Copy/Copy.edaproj");
    assert!(
        p.copy_mode(&target, Some(("Copy", &[])), Some(false), |_| Ok(()))
            .is_err()
    );
    assert!(!target.parent().unwrap().exists());
    p.copy_mode(&target, Some(("Copy", &[])), Some(true), |_| Ok(()))?;
    let copy = load_project(&target)?;
    assert_eq!(copy.manifest.constraints, vec![row]);
    assert_eq!(copy.manifest.managed(), Some(true));
    assert!(requirements::validate_source(&copy).is_ok());
    Ok(())
}
