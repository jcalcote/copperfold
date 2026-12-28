use anyhow::Result;
use eda_engine::{
    Command, Coordinate, Engine,
    commands::attachments::{Addition, Change, Removal},
    connectivity::compile,
    fixture,
};
use eda_format::{
    cfb, model_codec,
    project_io::{load_project, save_all},
};
use eda_model::{DocumentKind, Id, NetLabel, Point, Unit, schematic::SheetTerminal};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn setup() -> Result<(tempfile::TempDir, PathBuf, Engine)> {
    let dir = tempfile::Builder::new().prefix("members").tempdir()?;
    let p = dir.path().join("Target/Demo.edaproj");
    let s = fixture::project_only("Demo");
    save_all(&p, &s)?;
    Ok((dir, p, Engine::new(s)))
}
fn sheet(p: &Path, name: &str, port: bool) -> Result<(Addition, Id)> {
    let mut sch = fixture::empty_project(name).schematic;
    let page = &mut sch.sheets[0];
    page.name = name.into();
    if port {
        page.ports.push(SheetTerminal {
            off_sheet: false,
            hidden_reference: false,
            length: None,
            id: Id::new_v4(),
            name: "SENSE".into(),
            position: Point::new(500, 500),
            facing: Default::default(),
            io: Default::default(),
        });
    } else {
        sch.labels.push(NetLabel {
            style: Default::default(),
            id: Id::new_v4(),
            name: "SENSE".into(),
            position: Point::new(100, 100),
            sheet_id: page.id,
            color: None,
            power: None,
            global: false,
        });
    }
    let source = p
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join(format!("{name}.edasch"));
    cfb::write(&source, &model_codec::encode_schematic(&sch)?)?;
    Ok((Addition::review(p, source)?, sch.id))
}
#[test]
fn automatic_follows_ports_undo_reopen_and_primary_exclusion() -> Result<()> {
    let (_dir, p, mut e) = setup()?;
    let (a, first) = sheet(&p, "Alpha", false)?;
    let (b, second) = sheet(&p, "Beta", false)?;
    let (c, third) = sheet(&p, "Gamma", true)?;
    let (d, _) = sheet(&p, "Delta", true)?;
    let original = fs::read(&a.source)?;
    for item in [a, b] {
        e.save_membership(&p, Change::Add(vec![item]), |_| Ok(()))?;
    }
    assert_eq!(compile(e.snapshot()).len(), 1);
    let cmd = Command::PlaceSheetTerminal {
        owner: e.snapshot().schematic.sheets[0].id,
        name: "SENSE".into(),
        position: Coordinate {
            x: "1".into(),
            y: "1".into(),
            unit: Unit::Millimeter,
        },
        io: Default::default(),
        facing: None,
    };
    let transaction_id = e.execute(e.revision(), cmd)?.transaction_id.unwrap();
    assert_eq!(compile(e.snapshot()).len(), 3);
    e.execute(e.revision(), Command::Undo { transaction_id })?;
    assert_eq!(compile(e.snapshot()).len(), 1);
    e.execute(e.revision(), Command::Redo { transaction_id })?;
    assert_eq!(compile(e.snapshot()).len(), 3);
    let id = e.snapshot().schematic.sheets[0].ports[0].id;
    e.execute(
        e.revision(),
        Command::DeleteSchematicSelection {
            object_ids: vec![id],
        },
    )?;
    assert_eq!(compile(e.snapshot()).len(), 1);
    for item in [c, d] {
        e.save_membership(&p, Change::Add(vec![item]), |_| Ok(()))?;
        let s = load_project(&p)?;
        assert_eq!(compile(&s).len(), 3);
    }
    let fourth = e
        .snapshot()
        .manifest
        .documents
        .iter()
        .find(|d| d.path == "Delta.edasch")
        .unwrap()
        .id;
    for id in [fourth, third, first] {
        let rm = Removal::review(&p, e.snapshot(), id)?;
        e.save_membership(
            &p,
            Change::Remove {
                items: vec![rm],
                delete: false,
            },
            |_| Ok(()),
        )?;
    }
    let state = load_project(&p)?;
    assert_eq!(state.schematic.id, second);
    assert_eq!(compile(&state).len(), 1);
    assert_eq!(
        fs::read(p.parent().unwrap().join("Alpha.edasch"))?,
        original
    );
    Ok(())
}
#[test]
fn new_independent_page_saves_without_child_metadata_and_discards_cleanly() -> Result<()> {
    let (_dir, p, mut e) = setup()?;
    let (a, first) = sheet(&p, "Alpha", false)?;
    e.save_membership(&p, Change::Add(vec![a]), |_| Ok(()))?;
    for discard in [true, false] {
        let d = e.add_document(&p, DocumentKind::Schematic, Some("More"), None)?;
        if discard {
            e.resolve_pending(&p, &[], &[d.id], &Default::default())?;
            assert_eq!(e.snapshot().schematic.sheets.len(), 1);
        } else {
            e.resolve_pending(&p, &[d.id], &[], &Default::default())?;
            let state = load_project(&p)?;
            assert_eq!(state.schematic.id, first);
            assert_eq!(state.schematic.sheets.len(), 2);
            let raw = cfb::read(&p.parent().unwrap().join(&d.path))?;
            assert_eq!(model_codec::decode_schematic(&raw)?.sheets[0].file, None);
        }
    }
    Ok(())
}
#[test]
fn mixed_job_and_copy_file_publish_as_one_unit() -> Result<()> {
    use eda_model::outputs::{Generator, Layout};
    let (dir, p, mut e) = setup()?;
    let s = fixture::empty_project("source");
    let mut profile = eda_engine::outputs::profile(&s);
    profile.copies.push("guide.txt".into());
    profile.rows.push(Generator::CopyFiles);
    profile.folders[0].links.push(Generator::CopyFiles);
    let mut job = s.output_job;
    job.layout = Some(Layout {
        active: profile,
        inactive: vec![],
    });
    let file = dir.path().join("test.edaoutjob");
    fs::write(&file, eda_format::manifest::write_output_job(&job)?)?;
    let guide = dir.path().join("guide.txt");
    fs::write(&guide, b"assembly")?;
    let add = Addition::review(&p, file)?;
    assert!(
        e.save_membership(&p, Change::Add(vec![add.clone()]), |_| Ok(()))
            .is_err()
    );
    e.save_membership(
        &p,
        Change::Add(vec![add, Addition::review(&p, guide)?]),
        |_| Ok(()),
    )?;
    let target = p.parent().unwrap().join("guide.txt");
    fs::remove_file(&target)?;
    let reopened = load_project(&p)?;
    let id = *reopened.manifest.attachments.keys().next().unwrap();
    assert!(Removal::review(&p, &reopened, id).is_err());
    fs::write(&target, b"repaired")?;
    let remove = Removal::review(&p, &reopened, job.id)?;
    e.save_membership(
        &p,
        Change::Remove {
            items: vec![remove],
            delete: true,
        },
        |_| Ok(()),
    )?;
    assert!(Removal::review(&p, e.snapshot(), id).is_ok());
    assert!(!p.parent().unwrap().join("test.edaoutjob").exists());
    Ok(())
}

#[test]
fn pending_primary_and_second_discard_together() -> Result<()> {
    let (_dir, p, mut e) = setup()?;
    let original = fs::read(&p)?;
    let first = e.add_document(&p, DocumentKind::Schematic, Some("A"), None)?;
    let second = e.add_document(&p, DocumentKind::Schematic, Some("B"), None)?;
    assert_eq!(e.snapshot().manifest.automatic_root(), Some(first.id));
    e.resolve_pending(&p, &[], &[first.id, second.id], &Default::default())?;
    assert!(e.snapshot().manifest.automatic_root().is_none());
    assert!(e.snapshot().manifest.documents.is_empty());
    assert!(e.dirty_documents().is_empty() && e.pending().is_empty());
    assert_eq!(fs::read(&p)?, original);
    assert!(!p.parent().unwrap().join("A.edasch").exists());
    Ok(())
}

#[test]
fn routed_membership_rejects_same_ids_with_changed_pin_numbers() -> Result<()> {
    let (dir, p, mut e) = setup()?;
    let source = dir.path().join("Original/Power.edaproj");
    let state = load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )?;
    save_all(&source, &state)?;
    let path = source.parent().unwrap().join("symbols.edaschlib");
    let mut symbols = state.symbols.clone();
    for pin in symbols.symbols.iter_mut().flat_map(|sym| &mut sym.pins) {
        pin.number.insert(0, 'X');
    }
    cfb::write(&path, &model_codec::encode_symbols(&symbols)?)?;
    let files = state
        .manifest
        .documents
        .iter()
        .filter(|d| d.kind != DocumentKind::OutputJob)
        .map(|d| Addition::review(&p, source.parent().unwrap().join(&d.path)))
        .collect::<Result<Vec<_>>>()?;
    let original = fs::read(&p)?;
    let rev = e.revision();
    let err = e
        .save_membership(&p, Change::Add(files), |_| Ok(()))
        .unwrap_err();
    assert!(format!("{err:#}").contains("pin"), "{err:#}");
    assert_eq!(fs::read(&p)?, original);
    assert_eq!(e.revision(), rev);
    assert!(!p.parent().unwrap().join("power_io.edapcb").exists());
    Ok(())
}

#[test]
fn whole_routed_project_rejects_a_missing_library_and_copies_all_native_inputs() -> Result<()> {
    let (dir, p, mut e) = setup()?;
    let source = dir.path().join("Original/Power.edaproj");
    let state = load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )?;
    save_all(&source, &state)?;
    let files = state
        .manifest
        .documents
        .iter()
        .map(|d| Addition::review(&p, source.parent().unwrap().join(&d.path)))
        .collect::<Result<Vec<_>>>()?;
    let missing = files
        .iter()
        .filter(|f| !f.path.ends_with(".edapcblib"))
        .cloned()
        .collect();
    assert!(
        e.save_membership(&p, Change::Add(missing), |_| Ok(()))
            .is_err()
    );
    assert!(!p.parent().unwrap().join("power_io.edapcb").exists());
    e.save_membership(&p, Change::Add(files), |_| Ok(()))?;
    fs::remove_dir_all(source.parent().unwrap())?;
    let reopened = load_project(&p)?;
    assert_eq!(reopened.pcb, state.pcb);
    assert_eq!(reopened.symbols, state.symbols);
    assert_eq!(reopened.output_job, state.output_job);
    let rm = Removal::review(&p, &reopened, state.schematic.id)?;
    assert!(
        e.save_membership(
            &p,
            Change::Remove {
                items: vec![rm],
                delete: true
            },
            |_| Ok(())
        )
        .is_err()
    );
    assert_eq!(load_project(&p)?, reopened);
    Ok(())
}

#[test]
fn project_symbol_overlay_yields_to_subsequent_library_save() -> Result<()> {
    use eda_engine::free_symbols::{Definition, STREAM, payload};
    let (dir, p, mut e) = setup()?;
    let (a, _) = sheet(&p, "First", false)?;
    e.save_membership(&p, Change::Add(vec![a]), |_| Ok(()))?;
    let mut loose = fixture::power_io();
    let sch = &mut loose.schematic;
    sch.wires.clear();
    sch.junctions.clear();
    sch.labels.clear();
    sch.bindings.clear();
    sch.components.truncate(1);
    sch.components[0].footprint_id = None;
    loose
        .symbols
        .symbols
        .retain(|s| s.id == sch.components[0].symbol_id);
    let def = Definition::new(
        loose.symbols.id,
        "Components.edaschlib",
        &loose.symbols.symbols[0],
    );
    let id = def.symbol.id;
    loose.symbols.symbols[0] = def.symbol.clone();
    let mut doc = model_codec::encode_schematic(&loose.schematic)?;
    doc.extra_streams.insert(
        STREAM.into(),
        payload(&loose, &[(id, def)].into_iter().collect())?,
    );
    let source = dir.path().join("Second.edasch");
    cfb::write(&source, &doc)?;
    e.save_membership(&p, Change::Add(vec![Addition::review(&p, source)?]), |_| {
        Ok(())
    })?;
    let state = load_project(&p)?;
    assert_eq!(state.symbols, e.snapshot().symbols);
    assert_eq!(state.schematic.components[0].footprint_id, None);
    let docs = &state.manifest.documents;
    for sheets in [true, false] {
        let items = docs
            .iter()
            .filter(|d| (d.kind == DocumentKind::Schematic) == sheets)
            .map(|d| Removal::review(&p, e.snapshot(), d.id))
            .collect::<Result<Vec<_>>>()?;
        let change = Change::Remove {
            items,
            delete: false,
        };
        assert!(!e.preview_membership(&p, change.clone())?.is_empty());
        e.save_membership(&p, change, |_| Ok(()))?;
        e = Engine::new(load_project(&p)?);
    }
    assert!(e.snapshot().symbols.id.is_nil());
    let pair = docs
        .iter()
        .filter(|d| d.kind != DocumentKind::Schematic)
        .map(|d| Addition::review(&p, p.parent().unwrap().join(&d.path)))
        .collect::<Result<Vec<_>>>()?;
    e.save_membership(&p, Change::Add(pair), |_| Ok(()))?;
    let mut state = load_project(&p)?;
    assert_eq!(state.symbols, e.snapshot().symbols);
    assert!(state.symbols.symbols.iter().any(|x| x.id == id));
    state
        .symbols
        .symbols
        .iter_mut()
        .find(|s| s.id == id)
        .unwrap()
        .name = "Edited".into();
    state.symbols.revision += 1;
    save_all(&p, &state)?;
    assert_eq!(load_project(&p)?.symbols, state.symbols);
    Ok(())
}

#[test]
fn embedded_gates_use_complete_project_package_then_detach_and_rejoin() -> Result<()> {
    use eda_engine::{
        eco,
        free_symbols::{Definition, STREAM, payload},
        library::open_source,
    };
    let (dir, p, _) = setup()?;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/libraries/kicad-74hc02");
    let part = open_source("kicad", path.to_str().unwrap())?.resolve("74HC02")?;
    let footprint_id = part.footprint.id;
    let mut e = Engine::new(fixture::empty_project("Demo"));
    e.execute(
        e.revision(),
        Command::ImportLibraryPart {
            part: Box::new(part.clone()),
        },
    )?;
    fs::remove_file(&p)?;
    save_all(&p, e.snapshot())?;
    let mut e = Engine::new(load_project(&p)?);
    let mut loose = fixture::power_io();
    loose.symbols.symbols.clear();
    let sch = &mut loose.schematic;
    sch.wires.clear();
    sch.junctions.clear();
    sch.labels.clear();
    sch.bindings.clear();
    sch.components.truncate(2);
    let package_id = Id::new_v4();
    let mut registry = std::collections::HashMap::new();
    for (component, n) in sch.components.iter_mut().zip([2, 3]) {
        let gate = part
            .other_units
            .iter()
            .find(|s| s.unit.is_some_and(|u| u.number == n && u.style == 1))
            .unwrap();
        let d = Definition::new(loose.symbols.id, "Logic.edaschlib", gate);
        loose.symbols.symbols.push(d.symbol.clone());
        registry.insert(gate.id, d);
        component.package_id = Some(package_id);
        component.designator = "U1".into();
        component.value = "74HC02".into();
        component.symbol_id = gate.id;
        component.footprint_id = None;
    }
    let id = sch.id;
    let first = sch.components[0].id;
    let mut doc = model_codec::encode_schematic(sch)?;
    doc.extra_streams
        .insert(STREAM.into(), payload(&loose, &registry)?);
    doc.extra_streams
        .insert("Optional/Note".into(), b"retained".to_vec());
    let source = dir.path().join("Logic.edasch");
    cfb::write(&source, &doc)?;
    e.save_membership(&p, Change::Add(vec![Addition::review(&p, source)?]), |_| {
        Ok(())
    })?;
    let file = p.parent().unwrap().join("Logic.edasch");
    assert!(
        e.snapshot()
            .schematic
            .components
            .iter()
            .all(|c| c.footprint_id.is_none())
    );
    let saved = load_project(&p)?;
    for assign in [true, false] {
        let mut e = Engine::new(saved.clone());
        let cmd = if assign {
            Command::SetComponent {
                component_id: first,
                footprint_id: Some(Some(footprint_id)),
                designator: None,
                value: None,
            }
        } else {
            Command::DeleteSchematicSelection {
                object_ids: saved.schematic.components.iter().map(|c| c.id).collect(),
            }
        };
        e.execute(e.revision(), cmd)?;
        save_all(&p, e.snapshot())?;
        let mut e = Engine::new(load_project(&p)?);
        let doc = cfb::read(&file)?;
        assert!(!doc.extra_streams.contains_key(STREAM));
        assert_eq!(doc.extra_streams["Optional/Note"], b"retained");
        let rm = Removal::review(&p, e.snapshot(), id)?;
        e.save_membership(
            &p,
            Change::Remove {
                items: vec![rm],
                delete: false,
            },
            |_| Ok(()),
        )?;
        e.save_membership(
            &p,
            Change::Add(vec![Addition::review(&p, file.clone())?]),
            |_| Ok(()),
        )?;
        if assign {
            let proposal = eco::propose(e.snapshot(), e.revision());
            let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
            e.execute(
                e.revision(),
                Command::ApplyEco {
                    proposal,
                    enabled_row_ids,
                },
            )?;
            assert_eq!(e.snapshot().pcb.components.len(), 1);
            assert_eq!(
                e.snapshot().pcb.components[0].source_component_id,
                package_id
            );
            assert_eq!(e.snapshot().pcb.pads.len(), 14);
        } else {
            assert!(e.snapshot().schematic.components.is_empty());
        }
        fs::copy(dir.path().join("Logic.edasch"), &file)?;
    }
    Ok(())
}

#[test]
fn automatic_first_link_partitions_sibling_ports_until_wired() -> Result<()> {
    use eda_engine::hierarchy::Edit;
    let (_dir, path, mut e) = setup()?;
    for name in ["Top", "Left", "Right"] {
        let d = e.add_document(&path, DocumentKind::Schematic, Some(name), None)?;
        e.resolve_pending(&path, &[d.id], &[], &Default::default())?;
    }
    let pages = e.snapshot().schematic.sheets.clone();
    let parent = pages[0].id;
    let coord = |x: i64, y: i64| Coordinate {
        x: x.to_string(),
        y: y.to_string(),
        unit: Unit::Native,
    };
    let mut ports = vec![];
    for p in &pages[1..] {
        ports.push(
            e.execute(
                e.revision(),
                Command::PlaceSheetTerminal {
                    owner: p.id,
                    position: coord(500, 500),
                    name: "Signal".into(),
                    io: eda_model::schematic::PortDirection::Input,
                    facing: None,
                },
            )?
            .changed_object_ids[0],
        );
    }
    let joined = |s: &eda_model::ProjectState| {
        compile(s)
            .iter()
            .any(|n| ports.iter().all(|id| n.drawing_ids.contains(id)))
    };
    assert!(joined(e.snapshot()));
    let mut entries = vec![];
    for (i, page) in pages[1..].iter().enumerate() {
        let edit = Edit::Link {
            parent,
            child: page.id,
            at: Point::new(i as i64 * 20_000_000, 0),
        };
        let cmd = Command::Hierarchy {
            edit: Box::new(edit),
        };
        let id = e.execute(e.revision(), cmd.clone())?.changed_object_ids[0];
        assert!(e.execute(e.revision(), cmd).is_err());
        let entry = &e.snapshot().schematic.sheets[0]
            .symbols
            .iter()
            .find(|s| s.id == id)
            .unwrap()
            .entries[0];
        assert_eq!(entry.io, eda_model::schematic::PortDirection::Input);
        entries.push(entry.id);
        assert!(!joined(e.snapshot()));
    }
    let undo = |e: &mut Engine| {
        e.execute(
            e.revision(),
            Command::Undo {
                transaction_id: e.undo_tip().unwrap(),
            },
        )
    };
    e.execute(
        e.revision(),
        Command::PlaceWire {
            sheet_id: parent,
            vertices: vec![coord(0, 2_000_000), coord(20_000_000, 2_000_000)],
        },
    )?;
    assert!(joined(e.snapshot()));
    undo(&mut e)?;
    e.execute(
        e.revision(),
        Command::DeleteSchematicSelection {
            object_ids: entries,
        },
    )?;
    assert!(joined(e.snapshot()));
    undo(&mut e)?;
    assert!(!joined(e.snapshot()));
    save_all(&path, e.snapshot())?;
    assert!(!joined(&load_project(&path)?));
    Ok(())
}

#[test]
fn mixed_native_names_survive_save_reopen_and_rename() -> Result<()> {
    let (_dir, project, mut e) = setup()?;
    let before = fs::read(&project)?;
    for bad in ["Alpha.cfpcb", "Alpha.EDABOM", "Alpha.CFPROJ"] {
        assert!(
            e.add_document(&project, DocumentKind::Schematic, Some(bad), None)
                .is_err()
        );
    }
    assert_eq!(fs::read(&project)?, before);
    let sheet = e.add_document(
        &project,
        DocumentKind::Schematic,
        Some("Alpha.2.EdASch"),
        None,
    )?;
    let board = e.add_document(&project, DocumentKind::Pcb, Some("Alpha.2"), None)?;
    assert_eq!(sheet.path, "Alpha.2.EdASch");
    assert_eq!(board.path, "Alpha.2.cfpcb");
    e.resolve_pending(&project, &[sheet.id, board.id], &[], &Default::default())?;
    e.rename_document(&project, sheet.id, "Next.Version")?;
    let current = load_project(&project)?;
    assert!(
        current
            .manifest
            .documents
            .iter()
            .any(|d| d.id == sheet.id && d.path == "Next.Version.EdASch")
    );
    assert!(project.with_file_name("Alpha.2.cfpcb").is_file());
    assert!(!project.with_file_name("Next.Version.cfsch").exists());
    assert_eq!(
        e.member_destination(&project, sheet.id, "New")?,
        project.with_file_name("New.cfsch")
    );
    assert_eq!(
        e.member_destination(&project, sheet.id, "New.EdASch")?,
        project.with_file_name("New.EdASch")
    );
    assert!(
        e.member_destination(&project, sheet.id, "New.cfpcb")
            .is_err()
    );
    Ok(())
}

#[test]
fn simulation_default_requires_a_unique_same_stem_setup() -> Result<()> {
    let (_dir, project, _) = setup()?;
    let project = project.with_file_name("Rev.2.cfproj");
    let fresh = project.with_extension("cfsim");
    let old = project.with_extension("eDaSim");
    use eda_format::native::default_setup;
    assert_eq!(default_setup(&project)?, fresh);
    fs::write(&old, b"old")?;
    assert_eq!(default_setup(&project)?, old);
    fs::write(&fresh, b"new")?;
    assert!(default_setup(&project).is_err());
    assert_eq!(fs::read(&old)?, b"old");
    assert_eq!(fs::read(&fresh)?, b"new");
    Ok(())
}

#[test]
fn alias_collision_on_creation_and_first_save_leaves_the_project_unchanged() -> Result<()> {
    for (existing, proposed) in [
        ("Sheet1.cfsch", "sheet1.eDaSCH"),
        ("Sheet1.edasch", "Sheet1"),
    ] {
        let dir = tempfile::tempdir()?;
        let project = dir.path().join("Rev.A.cfproj");
        let mut state = fixture::empty_project("Rev.A");
        state
            .manifest
            .documents
            .iter_mut()
            .find(|doc| doc.kind == DocumentKind::Schematic)
            .unwrap()
            .path = existing.into();
        save_all(&project, &state)?;
        let original = fs::read(&project)?;
        let source = fs::read(dir.path().join(existing))?;
        let mut e = Engine::new(state);
        let rev = e.revision();
        assert!(
            e.add_document(&project, DocumentKind::Schematic, Some(proposed), None)
                .is_err()
        );
        assert_eq!(e.revision(), rev);
        let draft = e.add_document(&project, DocumentKind::Schematic, None, None)?;
        let snapshot = e.snapshot().clone();
        assert!(
            e.resolve_pending(
                &project,
                &[draft.id],
                &[],
                &[(draft.id, proposed.to_string())].into()
            )
            .is_err()
        );
        assert_eq!(e.snapshot(), &snapshot);
        assert_eq!(fs::read(&project)?, original);
        assert_eq!(fs::read(dir.path().join(existing))?, source);
        e.resolve_pending(
            &project,
            &[draft.id],
            &[],
            &[(draft.id, "PCB1".into())].into(),
        )?;
        assert!(dir.path().join("PCB1.cfsch").exists());
        assert!(dir.path().join("PCB1.cfpcb").exists());
    }
    Ok(())
}

#[test]
fn child_cannot_shadow_a_legacy_sheet_with_the_same_stem() {
    let mut state = fixture::empty_project("Root");
    state
        .manifest
        .documents
        .iter_mut()
        .find(|doc| doc.kind == DocumentKind::Schematic)
        .unwrap()
        .path = "Power.eDaScH".into();
    let parent = state.schematic.sheets[0].id;
    let mut e = Engine::new(state.clone());
    assert!(
        e.execute(
            e.revision(),
            Command::AddChildSheet {
                parent,
                name: "Power".into(),
                position: Coordinate {
                    x: "10".into(),
                    y: "10".into(),
                    unit: Unit::Millimeter
                },
            }
        )
        .unwrap_err()
        .to_string()
        .contains("already uses")
    );
    assert_eq!(e.snapshot(), &state);
}

#[test]
fn flat_connectors_are_distinct_and_keep_the_eye_across_reopen() -> Result<()> {
    use eda_engine::{
        cross_references::{Index, Settings},
        hierarchy::Edit,
        numbering, publishing,
    };
    let (_dir, path, mut e) = setup()?;
    for name in ["Source", "Peer", "Port"] {
        let d = e.add_document(&path, DocumentKind::Schematic, Some(name), None)?;
        e.resolve_pending(&path, &[d.id], &[], &Default::default())?;
    }
    let mut ids = vec![];
    for (i, p) in e.snapshot().schematic.sheets.clone().iter().enumerate() {
        let edit = Edit::Port {
            owner: p.id,
            at: Point::new(20_000_000, 15_000_000),
            io: Default::default(),
            facing: Default::default(),
            length: None,
            name: "SENSE".into(),
            off_sheet: i < 2,
        };
        ids.push(
            e.execute(
                e.revision(),
                Command::Hierarchy {
                    edit: Box::new(edit),
                },
            )?
            .changed_object_ids[0],
        );
    }
    let options = Settings {
        automatic: true,
        ..Default::default()
    };
    e.execute(
        e.revision(),
        Command::SetProjectOptions {
            references: Some(options),
            automatic: None,
            buses: None,
            net_colors: None,
            parameters: None,
            modes: Default::default(),
        },
    )?;
    let s = e.snapshot();
    let index = Index::build(s, &numbering::load(&s.manifest, &s.schematic)?)?;
    assert_eq!(
        index
            .targets(index.get(ids[0]))
            .map(|t| t.id)
            .collect::<Vec<_>>(),
        [ids[1]]
    );
    assert_eq!(index.targets(index.get(ids[2])).count(), 0);
    assert_eq!(compile(s).len(), 2);
    let visible = publishing::schematics(s, &Default::default())?;
    assert!(visible[0].svg.contains("#0033bd"));
    let cmd = Command::Hierarchy {
        edit: Box::new(Edit::ReferenceVisibility {
            id: ids[0],
            visible: false,
        }),
    };
    let transaction_id = e.execute(e.revision(), cmd)?.transaction_id.unwrap();
    save_all(&path, e.snapshot())?;
    let s = load_project(&path)?;
    assert!(s.schematic.sheets[0].ports[0].off_sheet);
    assert_eq!(Settings::read(&s.manifest), options);
    let hidden = publishing::schematics(&s, &Default::default())?;
    assert!(!hidden[0].svg.contains("#0033bd"));
    assert!(hidden[1].svg.contains("#0033bd"));
    e.execute(e.revision(), Command::Undo { transaction_id })?;
    assert_eq!(
        publishing::schematics(e.snapshot(), &Default::default())?[0].svg,
        visible[0].svg
    );
    Ok(())
}
