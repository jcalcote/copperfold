use eda_engine::{Command, Coordinate, fixture, undo::Origin};
use eda_format::project_io::{load_project, save_all};
use eda_model::{DocumentKind::*, Id, Unit};
use eda_session::{
    host::Host,
    ipc::{Client, Operation},
    owner::SessionMode,
};
use std::fs;
#[test]
fn empty_to_named_sheet_to_update_pcb() {
    sheet_to_board(false);
}
#[test]
fn reviewed_pcb_is_visible_during_eco_and_survives_placement() {
    sheet_to_board(true);
}
fn sheet_to_board(reviewed: bool) {
    let root = std::env::temp_dir().join(format!("filter-{}", Id::new_v4()));
    let path = root.join("Filter.edaproj");
    let s = fixture::project_only("Filter");
    save_all(&path, &s).unwrap();
    assert_eq!(s, load_project(&path).unwrap());
    let open = || {
        let h = Host::start(&path, SessionMode::Visible).unwrap();
        (h, Client::attach_as(&path, Origin::Desktop).unwrap())
    };
    let (host, c) = open();
    let get = |op| c.request(op).unwrap();
    let revision = get(Operation::Snapshot).project_revision;
    assert!(
        get(Operation::Snapshot)
            .result
            .unwrap()
            .get("pcb")
            .is_none()
    );
    for op in [
        Operation::ErcRun,
        Operation::DrcRun,
        Operation::EcoPropose,
        Operation::OutputsGenerate {
            job_id: None,
            destination: root.join("out"),
            checked_revision: revision,
        },
    ] {
        assert_eq!(get(op).error_code.as_deref(), Some("MissingDocument"));
    }
    assert!(!root.join("out").exists());
    let add = Operation::AddDocument {
        expected_revision: revision,
        kind: Schematic,
        name: None,
        page: None,
    };
    assert!(get(add.clone()).error_message.is_none());
    assert_eq!(get(add).error_code.as_deref(), Some("StaleRevision"));
    assert!(get(Operation::ErcRun).error_message.is_none());
    assert!(get(Operation::SaveAll).error_message.is_some());
    assert!(load_project(&path).unwrap().manifest.documents.is_empty());
    let draft = c.snapshot().unwrap();
    let sheet = draft.schematic.sheets[0].id;
    let mm = |v: &str| Coordinate {
        x: v.into(),
        y: "50".into(),
        unit: Unit::Millimeter,
    };
    let exec = |cmd| {
        let r = c
            .execute(get(Operation::ProjectGet).project_revision, cmd)
            .unwrap();
        assert_eq!(r.error_message, None);
        c.last_command_result(r).unwrap().transaction_id.unwrap()
    };
    exec(Command::AddComponent {
        catalog_part: None,
        package_id: None,
        mirrored: false,
        cut_wire: None,
        sheet_id: sheet,
        symbol_id: draft.symbols.symbols[0].id,
        footprint_id: Some(draft.footprints.footprints[0].id),
        designator: "J1".into(),
        value: "Filter".into(),
        rotation: 0,
        position: mm("50"),
    });
    let transaction_id = exec(Command::PlaceWire {
        sheet_id: sheet,
        vertices: vec![mm("5"), mm("10")],
    });
    exec(Command::Undo { transaction_id });
    exec(Command::Redo { transaction_id });
    fs::create_dir(root.join("src")).unwrap();
    let save = |name: &str| {
        get(Operation::SaveNamed {
            expected_revision: get(Operation::ProjectGet).project_revision,
            save: vec![draft.schematic.id],
            discard: vec![],
            names: [(draft.schematic.id, name.into())].into(),
        })
    };
    fs::write(root.join("Taken.cfsch"), b"foreign").unwrap();
    for bad in [
        "../bad",
        "NUL",
        "Taken",
        "src//bad",
        "missing/Filter",
        "src/con.txt",
    ] {
        assert!(save(bad).error_message.is_some(), "{bad}");
    }
    assert_eq!(fs::read(root.join("Taken.cfsch")).unwrap(), b"foreign");
    assert_eq!(save("src/Filter").error_message, None);
    drop(host);
    let saved = load_project(&path).unwrap();
    assert_eq!(saved.schematic.sheets[0].id, sheet);
    assert_eq!(saved.schematic.wires.len(), 1);
    assert!(!saved.schematic.bindings.is_empty());
    assert!(!saved.manifest.has(Pcb));
    let (host, c) = open();
    let get = |op| c.request(op).unwrap();
    let op = || Operation::AddDocument {
        expected_revision: get(Operation::ProjectGet).project_revision,
        kind: Pcb,
        name: Some("src/Filter".into()),
        page: None,
    };
    let observer = Client::attach_as(&path, Origin::Mcp).unwrap();
    assert!(!observer.snapshot().unwrap().manifest.has(Pcb));
    let mut b =
        eda_engine::board_default::configuration(&fixture::empty_project("Source").pcb.board)
            .unwrap();
    b.stack = eda_model::stack::preset(4);
    b.copper_layers = 4;
    if reviewed {
        let add = Operation::AddPcbDefault {
            expected_revision: get(Operation::ProjectGet).project_revision,
            board: Box::new(b.clone()),
        };
        assert!(observer.request(add.clone()).unwrap().error_code.is_some());
        assert_eq!(get(add.clone()).error_message, None);
        assert_eq!(get(add).error_code.as_deref(), Some("StaleRevision"));
        let draft = observer.snapshot().unwrap();
        assert_eq!(draft.pcb.board.stack, b.stack);
        assert_eq!(draft.schematic, saved.schematic);
        assert!(!load_project(&path).unwrap().manifest.has(Pcb));
    } else {
        assert_eq!(get(op()).error_message, None);
    }
    assert!(get(op()).error_message.is_some());
    let proposal = c.propose_eco().unwrap();
    assert!(!proposal.rows.is_empty());
    assert_eq!(
        c.execute(
            proposal.project_revision,
            Command::ApplyEco {
                enabled_row_ids: proposal.rows.iter().map(|r| r.id).collect(),
                proposal
            }
        )
        .unwrap()
        .error_message,
        None
    );
    if reviewed {
        let draft = observer.snapshot().unwrap();
        let component = &draft.pcb.components[0];
        let execute = |command| {
            let r = c
                .execute(get(Operation::ProjectGet).project_revision, command)
                .unwrap();
            assert_eq!(r.error_message, None);
            r
        };
        let result = execute(Command::MovePcbComponent {
            component_id: component.id,
            position: Coordinate {
                x: "15".into(),
                y: "15".into(),
                unit: Unit::Millimeter,
            },
            rotation: 90.into(),
            bottom: false,
        });
        let transaction_id = c
            .last_command_result(result)
            .unwrap()
            .transaction_id
            .unwrap();
        execute(Command::Undo { transaction_id });
        assert_eq!(observer.snapshot().unwrap().pcb.components[0], *component);
        execute(Command::Redo { transaction_id });
        assert_eq!(
            get(Operation::SaveNamed {
                expected_revision: get(Operation::ProjectGet).project_revision,
                save: vec![draft.pcb.id],
                discard: vec![],
                names: [(draft.pcb.id, "src/Filter".into())].into()
            })
            .error_message,
            None
        );
        assert_eq!(
            observer.snapshot().unwrap().pcb,
            load_project(&path).unwrap().pcb
        );
    }
    assert_eq!(get(Operation::SaveAll).error_message, None);
    drop(host);
    let both = load_project(&path).unwrap();
    assert_eq!(both.pcb.components.len(), 1);
    if reviewed {
        assert_eq!(both.pcb.board.outline, b.outline);
        assert_eq!(both.pcb.components[0].rotation, 90.into());
    } else {
        assert_eq!(
            both.pcb.board.outline[2],
            eda_model::Point::new(60_000_000, 40_000_000)
        );
    }
    assert!(!both.manifest.has(OutputJob));
    assert!(eda_engine::eco::propose(&both, revision).rows.is_empty());
    fs::remove_file(root.join("src/Filter.cfpcb")).unwrap();
    assert!(load_project(&path).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn board_first_and_discard_group_preserve_project_options() {
    let root = std::env::temp_dir().join(format!("pcb-{}", Id::new_v4()));
    let path = root.join("Board.edaproj");
    let state = fixture::project_only("Board");
    save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let c = Client::attach_as(&path, Origin::Desktop).unwrap();
    let get = |op| c.request(op).unwrap();
    let rev = || get(Operation::ProjectGet).project_revision;
    let add = |kind| {
        let r = get(Operation::AddDocument {
            expected_revision: rev(),
            kind,
            name: None,
            page: None,
        });
        assert_eq!(r.error_message, None);
        serde_json::from_value::<eda_model::DocumentRef>(r.result.unwrap())
            .unwrap()
            .id
    };
    let pcb = add(Pcb);
    let draft = c.snapshot().unwrap();
    assert_eq!(get(Operation::DrcRun).error_message, None);
    assert!(get(Operation::ErcRun).error_message.is_some());
    assert!(c.propose_eco().is_err());
    assert!(
        get(Operation::ObjectGet {
            object_id: draft.pcb.board.id
        })
        .error_message
        .is_none()
    );
    assert_eq!(
        c.execute(
            rev(),
            Command::SetStack {
                stack: eda_model::stack::preset(4)
            }
        )
        .unwrap()
        .error_message,
        None
    );
    let save = |id, name: &str| {
        get(Operation::SaveNamed {
            expected_revision: rev(),
            save: vec![id],
            discard: vec![],
            names: [(id, name.into())].into(),
        })
    };
    assert_eq!(save(pcb, "Board").error_message, None);
    let board = load_project(&path).unwrap();
    assert_eq!(board.pcb.board.copper_layers, 4);
    assert_eq!(board.pcb.id, pcb);
    assert!(!board.manifest.has(OutputJob));
    let original = fs::read(root.join("Board.cfpcb")).unwrap();
    let project = state.manifest.id;
    let job = add(OutputJob);
    let sh = add(Schematic);
    let opts = vec![eda_model::parameters::Parameter {
        name: "Project".into(),
        value: "Board".into(),
    }];
    let before = rev();
    assert_eq!(
        c.execute(
            rev(),
            Command::SetProjectParameters {
                parameters: opts.clone()
            }
        )
        .unwrap()
        .error_message,
        None
    );
    let review = |expected_revision, save, discard| {
        get(Operation::ResolveDocuments {
            expected_revision,
            save,
            discard,
        })
    };
    assert!(
        review(before, vec![project], vec![sh, job])
            .error_message
            .is_some()
    );
    assert!(
        review(rev(), vec![project, job], vec![sh])
            .error_message
            .is_some()
    );
    assert!(save(sh, "Board").error_message.is_some());
    assert!(!root.join("Board.cfsch").exists());
    assert!(
        get(Operation::SaveDocument {
            document_id: project
        })
        .error_message
        .is_some()
    );
    assert_eq!(
        review(rev(), vec![project], vec![sh, job]).error_message,
        None
    );
    assert_eq!(
        get(Operation::DocumentStatus).result,
        Some(serde_json::json!([]))
    );
    assert_eq!(
        load_project(&path).unwrap().manifest.parameters().unwrap(),
        opts
    );
    assert_eq!(fs::read(root.join("Board.cfpcb")).unwrap(), original);
    assert_eq!(c.snapshot().unwrap().pcb, board.pcb);
    let job = add(OutputJob);
    assert_eq!(
        c.execute(
            rev(),
            Command::SetOutputJob {
                gerber_layers: vec!["top_copper".into()],
                drill_enabled: false,
                drc_enabled: false
            }
        )
        .unwrap()
        .error_message,
        None
    );
    assert_eq!(save(job, "Fabrication").error_message, None);
    drop(host);
    let after = load_project(&path).unwrap();
    assert_eq!(after.output_job.id, job);
    assert!(!after.output_job.drill_enabled);
    assert!(!after.manifest.has(Schematic));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn job_first_then_two_drafts_with_stale_dialog() {
    let root = std::env::temp_dir().join(format!("job-{}", Id::new_v4()));
    let path = root.join("Board.edaproj");
    let initial = fixture::project_only("Board");
    save_all(&path, &initial).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let c = Client::attach_as(&path, Origin::Desktop).unwrap();
    let agent = Client::attach_as(&path, Origin::Mcp).unwrap();
    let get = |op| c.request(op).unwrap();
    let rev = || get(Operation::ProjectGet).project_revision;
    let add = |kind| {
        let r = get(Operation::AddDocument {
            expected_revision: rev(),
            kind,
            name: None,
            page: None,
        });
        assert_eq!(r.error_message, None);
        serde_json::from_value::<eda_model::DocumentRef>(r.result.unwrap())
            .unwrap()
            .id
    };
    let job = add(OutputJob);
    let root_id = initial.manifest.id;
    let save = |expected_revision, save, names| {
        get(Operation::SaveNamed {
            expected_revision,
            save,
            discard: vec![],
            names,
        })
    };
    assert_eq!(
        save(rev(), vec![job], [(job, "Fabrication".into())].into()).error_message,
        None
    );
    let file = root.join("Fabrication.cfoutjob");
    let original = fs::read(&file).unwrap();
    let destination = root.join("out");
    assert!(
        get(Operation::OutputsGenerate {
            job_id: None,
            destination: destination.clone(),
            checked_revision: rev()
        })
        .error_message
        .is_some()
    );
    assert!(!destination.exists());
    assert!(load_project(&path).unwrap().symbols.id.is_nil());
    let sh = add(Schematic);
    let pcb = add(Pcb);
    let old = rev();
    let rename = eda_engine::outputs::Edit::AddJob {
        name: "Assembly".into(),
    };
    assert_eq!(
        agent
            .execute(old, Command::EditOutputs { edit: rename })
            .unwrap()
            .error_message,
        None
    );
    let names = || [(pcb, "Board".into()), (sh, "Board".into())].into();
    assert_eq!(
        save(old, vec![root_id], names()).error_code.as_deref(),
        Some("StaleRevision")
    );
    assert!(!root.join("Board.cfpcb").exists());
    assert_eq!(
        get(Operation::SaveDocument { document_id: job }).error_message,
        None
    );
    assert_ne!(fs::read(&file).unwrap(), original);
    let saved = load_project(&path).unwrap();
    assert_eq!(saved.manifest.documents.len(), 1);
    assert_eq!(saved.output_job.layout.unwrap().inactive.len(), 1);
    let before = fs::read(&path).unwrap();
    assert!(
        save(
            rev(),
            vec![root_id],
            [(sh, "Board".into()), (pcb, "../bad".into())].into()
        )
        .error_message
        .is_some()
    );
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!root.join("Board.cfsch").exists());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&root, root.join("alias")).unwrap();
        assert!(
            save(
                rev(),
                vec![root_id],
                [(sh, "Board".into()), (pcb, "alias/bad".into())].into()
            )
            .error_message
            .is_some()
        );
    }
    assert_eq!(save(rev(), vec![root_id], names()).error_message, None);
    drop(host);
    let state = load_project(&path).unwrap();
    assert_eq!(state.manifest.documents.len(), 5);
    assert_eq!(state.schematic.id, sh);
    assert_eq!(state.pcb.id, pcb);
    assert!(
        !state
            .manifest
            .extensions
            .contains_key("extension.copperfold_membership")
    );
    let original = state.manifest;
    let write = |manifest: &eda_model::Manifest| {
        fs::write(
            &path,
            eda_format::manifest::write_project(manifest).unwrap(),
        )
        .unwrap()
    };
    for count in [1, 3, 5] {
        let mut damaged = original.clone();
        damaged.documents.truncate(5 - count);
        // Keep panel metadata valid so load still tests undeclared missing roles.
        damaged.sync_display_order();
        write(&damaged);
        assert!(load_project(&path).is_err());
    }
    let mut damage = initial.manifest;
    for (key, bad) in [("version", "2"), ("absent", "\"Schematic\"")] {
        let mut altered = damage.clone();
        altered
            .extensions
            .get_mut("extension.copperfold_membership")
            .unwrap()
            .insert(key.into(), bad.into());
        write(&altered);
        assert!(load_project(&path).is_err());
    }
    damage.documents = original.documents;
    write(&damage);
    assert!(load_project(&path).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn dependent_drafts_cannot_outlive_a_discarded_root() {
    for kind in [Pcb, Schematic] {
        for publish in [false, true] {
            let root = std::env::temp_dir().join(format!("related-{}", Id::new_v4()));
            let path = root.join("Test.edaproj");
            let initial = fixture::project_only("Test");
            let project = initial.manifest.id;
            save_all(&path, &initial).unwrap();
            let host = Host::start(&path, SessionMode::Visible).unwrap();
            let c = Client::attach_as(&path, Origin::Desktop).unwrap();
            let get = |op| c.request(op).unwrap();
            let rev = || get(Operation::ProjectGet).project_revision;
            let added = get(Operation::AddDocument {
                expected_revision: rev(),
                kind,
                name: None,
                page: None,
            });
            let source = serde_json::from_value::<eda_model::DocumentRef>(added.result.unwrap())
                .unwrap()
                .id;
            let s = c.snapshot().unwrap();
            let cmd = if kind == Pcb {
                let mut book = eda_engine::publishing::Book::read(&s).unwrap();
                book.documents
                    .push(eda_engine::publishing::Drawing::standard(&s));
                Command::SetDocumentation {
                    book: serde_json::json!(book),
                }
            } else {
                Command::AddChildSheet {
                    parent: s.schematic.sheets[0].id,
                    name: "IO".into(),
                    position: Coordinate {
                        x: "30".into(),
                        y: "126".into(),
                        unit: Unit::Millimeter,
                    },
                }
            };
            assert_eq!(c.execute(rev(), cmd).unwrap().error_message, None);
            let before = c.snapshot().unwrap();
            let dependent = before
                .manifest
                .documents
                .iter()
                .find(|d| d.id != source && matches!(d.kind, Drawing | Schematic))
                .unwrap();
            let expected_revision = rev();
            let dirty = get(Operation::DocumentStatus).result;
            for save in [vec![], vec![project, dependent.id]] {
                let r = get(Operation::ResolveDocuments {
                    expected_revision,
                    save,
                    discard: vec![source],
                });
                assert!(r.error_message.unwrap().contains("related documents"));
                assert_eq!(rev(), expected_revision);
                assert_eq!(c.snapshot().unwrap(), before);
                assert_eq!(get(Operation::DocumentStatus).result, dirty);
                assert_eq!(load_project(&path).unwrap(), initial);
            }
            let op = if publish {
                Operation::SaveNamed {
                    expected_revision,
                    save: vec![source],
                    discard: vec![],
                    names: [(source, "Test".into())].into(),
                }
            } else {
                Operation::ResolveDocuments {
                    expected_revision,
                    save: vec![],
                    discard: vec![project, source, dependent.id],
                }
            };
            assert_eq!(get(op).error_message, None);
            assert_eq!(
                get(Operation::DocumentStatus).result,
                Some(serde_json::json!([]))
            );
            drop(host);
            let reopened = load_project(&path).unwrap();
            assert_eq!(reopened.manifest.has(kind), publish);
            assert_eq!(root.join(&dependent.path).exists(), publish);
            assert_eq!(reopened.manifest.documents.contains(dependent), publish);
            fs::remove_dir_all(root).unwrap();
        }
    }
}

#[test]
fn direct_outputs_only_require_their_real_sources() {
    use eda_engine::export::{DirectReport, OutputManifest};
    use eda_model::outputs::Generator::{Bom, PickPlace};
    for kinds in [vec![Schematic], vec![Pcb], vec![Schematic, Pcb]] {
        let root = std::env::temp_dir().join(format!("direct-{}", Id::new_v4()));
        let path = root.join("Test.edaproj");
        save_all(&path, &fixture::project_only("Test")).unwrap();
        let host = Host::start(&path, SessionMode::Background).unwrap();
        let c = Client::attach_as(&path, Origin::Mcp).unwrap();
        let get = |op| c.request(op).unwrap();
        let rev = || get(Operation::ProjectGet).project_revision;
        for &kind in &kinds {
            let r = get(Operation::AddDocument {
                expected_revision: rev(),
                kind,
                name: Some("Test".into()),
                page: None,
            });
            assert_eq!(r.error_message, None);
        }
        assert_eq!(get(Operation::SaveAll).error_message, None);
        let s = c.snapshot().unwrap();
        assert!(!s.manifest.has(OutputJob));
        let check = |manifest: OutputManifest| {
            assert!(!manifest.job_id.is_nil());
            assert!(!manifest.files.is_empty());
            assert!(
                !manifest
                    .document_revisions
                    .contains_key(&manifest.job_id.to_string())
            );
            assert!(
                manifest.document_revisions.keys().all(|id| s
                    .manifest
                    .documents
                    .iter()
                    .any(|d| d.id.to_string() == *id))
            );
        };
        for (generator, source) in [(Bom, Schematic), (PickPlace, Pcb)] {
            let choices = DirectReport {
                generator,
                report: Default::default(),
                flags: vec![],
                variant: None,
            };
            let destination = root.join(format!("{generator:?}"));
            let reply = get(Operation::DirectReport {
                destination: destination.clone(),
                checked_revision: rev(),
                choices: Box::new(choices.clone()),
            });
            if kinds.contains(&source) {
                assert_eq!(reply.error_message, None);
                check(serde_json::from_value(reply.result.unwrap()).unwrap());
            } else {
                assert!(choices.snapshot(&s).is_err());
                assert_eq!(reply.error_code.as_deref(), Some("MissingDocument"));
                assert!(!destination.exists());
            }
        }
        if kinds.contains(&Pcb) {
            check(
                eda_engine::export::direct(
                    &s,
                    rev(),
                    &root.join("plots"),
                    Default::default(),
                    vec!["top_copper".into()],
                    false,
                )
                .unwrap(),
            );
        }
        assert_eq!(c.snapshot().unwrap(), s);
        assert_eq!(
            get(Operation::DocumentStatus).result,
            Some(serde_json::json!([]))
        );
        drop(host);
        assert!(!load_project(&path).unwrap().manifest.has(OutputJob));
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn reviewed_job_is_revision_checked_and_desktop_owned() {
    let root = std::env::temp_dir().join(format!("job-default-{}", Id::new_v4()));
    let path = root.join("Job.edaproj");
    save_all(&path, &fixture::project_only("Job")).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let c = Client::attach_as(&path, Origin::Desktop).unwrap();
    let agent = Client::attach_as(&path, Origin::Mcp).unwrap();
    let rev = || c.request(Operation::ProjectGet).unwrap().project_revision;
    let stale = rev();
    let mut job = eda_engine::job_default::read(include_bytes!(
        "../../../fixtures/power_io_routed/fabrication.edaoutjob"
    ))
    .unwrap();
    job.layout.as_mut().unwrap().active.all_copper = Some(false);
    let adopt = |expected_revision| Operation::AddJobDefault {
        expected_revision,
        job: Box::new(job.clone()),
    };
    assert!(agent.request(adopt(stale)).unwrap().error_message.is_some());
    assert_eq!(rev(), stale);
    assert_eq!(
        c.request(Operation::AddDocument {
            expected_revision: stale,
            kind: Schematic,
            name: None,
            page: None
        })
        .unwrap()
        .error_message,
        None
    );
    assert_eq!(
        c.request(adopt(stale)).unwrap().error_code.as_deref(),
        Some("StaleRevision")
    );
    assert_eq!(c.request(adopt(rev())).unwrap().error_message, None);
    let s = agent.snapshot().unwrap();
    assert_ne!(s.output_job.id, job.id);
    assert!(s.manifest.has(OutputJob));
    assert!(!load_project(&path).unwrap().manifest.has(OutputJob));
    let out = root.join("missing");
    assert!(
        agent
            .request(Operation::OutputsGenerate {
                job_id: None,
                destination: out.clone(),
                checked_revision: rev()
            })
            .unwrap()
            .error_message
            .unwrap()
            .contains("PCB")
    );
    assert!(!out.exists());
    drop(host);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn active_bom_first_save_history_and_external_change() {
    let root = std::env::temp_dir().join(format!("bom-{}", Id::new_v4()));
    let path = root.join("Bare.edaproj");
    let s = fixture::project_only("Bare");
    save_all(&path, &s).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let c = Client::attach_as(&path, Origin::Desktop).unwrap();
    let get = |op| c.request(op).unwrap();
    let revision = || get(Operation::ProjectGet).project_revision;
    let add = |name: &str| Operation::AddBom {
        expected_revision: revision(),
        name: name.into(),
        settings: Default::default(),
    };
    for bad in ["../Escape", "/absolute", "CON", "", ".eda/bom"] {
        assert!(get(add(bad)).error_message.is_some());
    }
    assert!(load_project(&path).unwrap().manifest.documents.is_empty());
    assert_eq!(
        get(Operation::BomSnapshot).error_code.as_deref(),
        Some("MissingDocument")
    );
    let op = add("Order");
    assert_eq!(get(op.clone()).error_message, None);
    assert_eq!(get(op).error_code.as_deref(), Some("StaleRevision"));
    assert!(get(add("Another")).error_message.is_some());
    let snapshot = get(Operation::BomSnapshot);
    assert_eq!(snapshot.error_code, None);
    let empty: eda_model::ProjectState = serde_json::from_value(snapshot.result.unwrap()).unwrap();
    assert!(eda_engine::active_bom::check_population(&empty).is_err());
    assert!(eda_engine::active_bom::report(&empty, 1).is_empty());
    let b = load_project(&path).unwrap().active_bom.unwrap();
    let document_id = b.id;
    assert_eq!(
        get(Operation::DocumentGet { document_id }).result,
        Some(serde_json::to_value(&b).unwrap())
    );
    let mut settings = b.settings;
    settings.quantity = 1_000_000;
    assert_eq!(
        c.execute(
            revision(),
            Command::SetActiveBom {
                settings: Box::new(settings)
            }
        )
        .unwrap()
        .error_message,
        None
    );
    assert_eq!(
        get(Operation::SaveDocument { document_id }).error_message,
        None
    );
    let versions = get(Operation::LocalVersions { document_id })
        .result
        .unwrap();
    let key = versions[0]["key"].as_str().unwrap();
    let cmd = eda_session::local_history::restore(&path, &c.snapshot().unwrap(), document_id, key)
        .unwrap();
    assert_eq!(c.execute(revision(), cmd).unwrap().error_message, None);
    assert_eq!(
        c.snapshot().unwrap().active_bom.unwrap().settings.quantity,
        1
    );
    assert_eq!(
        get(Operation::SaveDocumentAs {
            document_id,
            expected_revision: revision(),
            stem: "Copy".into()
        })
        .error_message,
        None
    );
    assert_eq!(
        get(Operation::RenameDocument {
            document_id,
            expected_revision: revision(),
            stem: "Latest".into()
        })
        .error_message,
        None
    );
    let latest = root.join("Latest.cfbom");
    assert!(
        latest.exists() && root.join("Order.cfbom").exists() && !root.join("Copy.cfbom").exists()
    );
    assert_eq!(
        load_project(&path).unwrap().active_bom.unwrap().id,
        document_id
    );
    fs::write(&latest, "damaged").unwrap();
    assert_eq!(
        get(Operation::SaveAll).error_code.as_deref(),
        Some("ExternalChange")
    );
    assert_eq!(
        get(Operation::BomSnapshot).error_code.as_deref(),
        Some("ExternalChange")
    );
    drop(host);
    assert!(load_project(&path).is_err());
    fs::remove_file(latest).unwrap();
    assert!(load_project(&path).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn attached_eco_cannot_bypass_unsaved_rules_or_reuse_a_stale_proposal() {
    let root = std::env::temp_dir().join(format!("constraints-{}", Id::new_v4()));
    let path = root.join("Power.edaproj");
    let mut s = fixture::power_io();
    s.manifest.set_workflow(true);
    save_all(&path, &s).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let desktop = Client::attach_as(&path, Origin::Desktop).unwrap();
    let client = Client::attach_as(&path, Origin::Mcp).unwrap();
    let proposal = client.propose_eco().unwrap();
    let enabled_row_ids: Vec<_> = proposal.rows.iter().map(|r| r.id).collect();
    let validate = || {
        client
            .request(Operation::EcoValidate {
                proposal: proposal.clone(),
                enabled_row_ids: enabled_row_ids.clone(),
            })
            .unwrap()
    };
    assert!(validate().error_code.is_none());
    for drafts in [[true, false], [false, true], [true, true]] {
        let response = desktop
            .request(Operation::GuardRequirements { drafts })
            .unwrap();
        assert!(client.propose_eco().is_err());
        assert_eq!(validate().error_code.as_deref(), Some("UnsavedConstraints"));
        let failed = client
            .execute(
                response.project_revision,
                Command::ApplyEco {
                    proposal: proposal.clone(),
                    enabled_row_ids: enabled_row_ids.clone(),
                },
            )
            .unwrap();
        assert!(failed.error_message.unwrap().contains("Unsaved"));
    }
    desktop
        .request(Operation::GuardRequirements { drafts: [false; 2] })
        .unwrap();
    assert_eq!(validate().error_code.as_deref(), Some("StaleEco"));
    assert!(client.propose_eco().is_ok());
    drop(host);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn retry_pair_after_partial_save_keeps_owner_guard() {
    let root = std::env::temp_dir().join(format!("library-retry-{}", Id::new_v4()));
    let path = root.join("Retry.edaproj");
    let mut s = fixture::empty_project("Retry");
    for d in &mut s.manifest.documents {
        if matches!(d.kind, SymbolLibrary | FootprintLibrary) {
            let folder = if d.kind == FootprintLibrary {
                "Models"
            } else {
                "Symbols"
            };
            fs::create_dir_all(root.join(folder)).unwrap();
            d.path = format!("{folder}/{}", d.path);
        }
    }
    save_all(&path, &s).unwrap();
    let reopened = load_project(&path).unwrap();
    let second = reopened
        .manifest
        .documents
        .iter()
        .rfind(|d| matches!(d.kind, SymbolLibrary | FootprintLibrary))
        .unwrap();
    let blocked = root
        .join(&second.path)
        .parent()
        .unwrap()
        .join(".eda/history");
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let c = Client::attach_as(&path, Origin::Desktop).unwrap();
    let part = eda_engine::library::authoring::blank();
    let r = c
        .execute(
            c.request(Operation::ProjectGet).unwrap().project_revision,
            Command::SaveCustomPart {
                part: Box::new(part.clone()),
                previous: None,
            },
        )
        .unwrap();
    assert_eq!(r.error_message, None);
    for id in [s.symbols.id, s.footprints.id] {
        for op in [
            Operation::SaveDocument { document_id: id },
            Operation::ResolveDocuments {
                expected_revision: r.project_revision,
                save: vec![],
                discard: vec![id],
            },
        ] {
            assert_eq!(
                c.request(op).unwrap().error_code.as_deref(),
                Some("LinkedLibraries")
            );
        }
    }

    fs::create_dir_all(blocked.parent().unwrap()).unwrap();
    fs::write(&blocked, b"block directory creation").unwrap();
    let failure = c.request(Operation::SaveAll).unwrap();
    assert!(failure.error_message.unwrap().contains("retry Save All"));
    let intent = eda_format::project_io::inspect_save_intent(&path)
        .unwrap()
        .unwrap();
    assert_eq!(
        intent.iter().map(|x| x.state).collect::<Vec<_>>(),
        ["target", "prior"]
    );
    fs::remove_file(blocked).unwrap();
    let sheet = root.join("Sheet1.cfsch");
    let bytes = fs::read(&sheet).unwrap();
    fs::write(&sheet, b"foreign").unwrap();
    assert_eq!(
        c.request(Operation::SaveAll).unwrap().error_code.as_deref(),
        Some("ExternalChange")
    );
    fs::write(&sheet, bytes).unwrap();
    assert_eq!(c.request(Operation::SaveAll).unwrap().error_message, None);
    drop(host);
    let reopened = load_project(&path).unwrap();
    assert!(reopened.symbols.symbols.contains(&part.symbol));
    assert!(reopened.footprints.footprints.contains(&part.footprint));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn partial_saves_cannot_orphan_new_or_deleted_library_pairs() {
    let root = std::env::temp_dir().join(format!("library-links-{}", Id::new_v4()));
    let path = root.join("Links.edaproj");
    let mut s = fixture::empty_project("Links");
    s.manifest.documents.retain(|d| d.kind != OutputJob);
    s.output_job = Default::default();
    s.manifest.update_membership();
    save_all(&path, &s).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let c = Client::attach_as(&path, Origin::Desktop).unwrap();
    let get = |op| c.request(op).unwrap();
    let revision = || get(Operation::ProjectGet).project_revision;
    let execute = |cmd| assert_eq!(c.execute(revision(), cmd).unwrap().error_message, None);
    let mut part = eda_engine::library::authoring::blank();
    part.symbol.name = "Orphan".into();
    execute(Command::SaveCustomPart {
        part: Box::new(part.clone()),
        previous: None,
    });
    execute(Command::AddComponent {
        catalog_part: None,
        package_id: None,
        mirrored: false,
        cut_wire: None,
        footprint_id: None,
        sheet_id: s.schematic.sheets[0].id,
        symbol_id: part.symbol.id,
        position: Coordinate {
            x: "30".into(),
            y: "30".into(),
            unit: Unit::Millimeter,
        },
        rotation: 0,
        designator: "U999".into(),
        value: "Orphan".into(),
    });
    execute(Command::SetProjectParameters {
        parameters: vec![eda_model::parameters::Parameter {
            name: "Author".into(),
            value: "Example".into(),
        }],
    });
    assert_eq!(
        get(Operation::SaveDocument {
            document_id: s.manifest.id
        })
        .error_message,
        None
    );
    let sheet = s.schematic.id;
    let pair = vec![s.symbols.id, s.footprints.id];
    let reject = |op| {
        let before = revision();
        assert!(get(op).error_message.is_some());
        assert_eq!(revision(), before);
        load_project(&path).unwrap();
    };
    reject(Operation::SaveDocument { document_id: sheet });
    reject(Operation::SaveDocumentAs {
        document_id: sheet,
        stem: "Detached".into(),
        expected_revision: revision(),
    });
    reject(Operation::ResolveDocuments {
        expected_revision: revision(),
        save: vec![sheet],
        discard: vec![],
    });
    reject(Operation::PrepareClose {
        expected_revision: revision(),
        save: vec![sheet],
        discard: vec![],
        names: Default::default(),
    });
    reject(Operation::ResolveDocuments {
        expected_revision: revision(),
        save: vec![sheet],
        discard: pair.clone(),
    });
    assert_eq!(
        get(Operation::AddDocument {
            expected_revision: revision(),
            kind: OutputJob,
            name: None,
            page: None
        })
        .error_message,
        None
    );
    let job = c.snapshot().unwrap().output_job.id;
    let named = |save| Operation::SaveNamed {
        expected_revision: revision(),
        save,
        discard: vec![],
        names: [(job, "Release".to_string())].into(),
    };
    reject(named(vec![sheet, job]));
    assert!(!root.join("Release.cfoutjob").exists());
    assert!(load_project(&path).unwrap().schematic.components.is_empty());
    assert_eq!(
        get(named(vec![sheet, job, s.symbols.id, s.footprints.id])).error_message,
        None
    );
    let saved = load_project(&path).unwrap();
    let instance = &saved.schematic.components[0];
    assert_eq!(instance.symbol_id, part.symbol.id);
    assert_eq!(instance.footprint_id, Some(part.footprint.id));
    execute(Command::DeleteSchematicComponent {
        component_id: instance.id,
    });
    // Same IDs with a different terminal location must also stay together.
    let mut edited = part.clone();
    let previous = edited.symbol.import.as_mut().unwrap();
    let previous = std::mem::replace(&mut previous.revision, Id::new_v4().to_string());
    edited.footprint.pads[0].position.x -= 100_000;
    execute(Command::SaveCustomPart {
        part: Box::new(edited),
        previous: Some(previous),
    });
    reject(Operation::ResolveDocuments {
        expected_revision: revision(),
        save: pair.clone(),
        discard: vec![],
    });
    reject(Operation::ResolveDocuments {
        expected_revision: revision(),
        save: vec![],
        discard: vec![sheet],
    });
    execute(Command::DeleteCustomParts {
        symbols: vec![part.symbol.id],
    });
    reject(Operation::ResolveDocuments {
        expected_revision: revision(),
        save: pair.clone(),
        discard: vec![],
    });
    reject(Operation::PrepareClose {
        expected_revision: revision(),
        save: pair.clone(),
        discard: vec![sheet],
        names: Default::default(),
    });
    reject(Operation::ResolveDocuments {
        expected_revision: revision(),
        save: vec![],
        discard: vec![sheet],
    });
    assert_eq!(load_project(&path).unwrap(), saved);
    assert_eq!(
        get(Operation::SaveDocument { document_id: sheet }).error_message,
        None
    );
    assert!(load_project(&path).unwrap().schematic.components.is_empty());
    assert_eq!(get(Operation::SaveAll).error_message, None);
    drop(host);
    assert!(
        !load_project(&path)
            .unwrap()
            .symbols
            .symbols
            .contains(&part.symbol)
    );
    drop(Host::start(&path, SessionMode::Visible).unwrap());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn membership_restart_reserves_whole_group_before_rollback() -> anyhow::Result<()> {
    use eda_session::{lease::Lease, owner::ProjectOwner};
    use sha2::{Digest, Sha256};
    let root = std::env::temp_dir().join(format!("membership-{}", Id::new_v4()));
    let project = root.join("test.edaproj");
    save_all(&project, &fixture::project_only("Demo"))?;
    let journal = root.join(".eda/membership");
    fs::create_dir_all(&journal)?;
    let names = ["one.txt", "two.txt"];
    for (i, name) in names.iter().enumerate() {
        let file = root.join(name);
        fs::write(&file, name)?;
        fs::hard_link(file, journal.join(i.to_string()))?;
    }
    let intent = serde_json::json!({
        "prior":format!("{:x}",Sha256::digest(fs::read(&project)?)),
        "target":"future","delete":false,"names":names,
        "hashes":names.map(|name|format!("{:x}",Sha256::digest(name)))
    });
    fs::write(journal.join("intent"), serde_json::to_vec(&intent)?)?;
    let open = || ProjectOwner::acquire(&project, SessionMode::Visible);
    for file in [root.join(names[1]), journal.join("1")] {
        let _writer = Lease::acquire(&file, true)?;
        assert!(open().is_err());
        assert!(journal.join("intent").exists());
        for (i, name) in names.iter().enumerate() {
            assert_eq!(fs::read_to_string(root.join(name))?, *name);
            assert_eq!(fs::read_to_string(journal.join(i.to_string()))?, *name);
        }
    }
    drop(open()?);
    assert!(!journal.exists());
    assert!(names.iter().all(|name| !root.join(name).exists()));
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn snapshot_reserves_and_replaces_one_member_at_a_time() -> anyhow::Result<()> {
    let root = std::env::temp_dir().join(format!("snapshot-{}", Id::new_v4()));
    let path = root.join("Complete.edaproj");
    let mut e = eda_engine::Engine::new(fixture::power_io());
    save_all(&path, e.snapshot())?;
    e.add_bom(&path, "Parts", Default::default())?;
    let s = load_project(&path)?;
    fs::create_dir(root.join("nested"))?;
    let host = Host::start(&path, SessionMode::Visible)?;
    let c = Client::attach_as(&path, Origin::Desktop)?;
    let rev = || {
        c.request(Operation::DocumentStatus)
            .unwrap()
            .project_revision
    };
    let snapshot = |id, name: &str, copy, expected_revision| {
        c.request(Operation::SaveSnapshot {
            document_id: id,
            destination: root.join(name),
            copy,
            expected_revision,
        })
        .unwrap()
    };
    for doc in &s.manifest.documents {
        let before = rev();
        let old = fs::read(root.join(&doc.path))?;
        let name = format!("nested/{}", doc.path);
        let backup = format!("copy-{}", doc.path);
        let lock = eda_session::lease::Lease::acquire(&root.join(&name), true)?;
        assert!(
            snapshot(doc.id, &name, false, before)
                .error_message
                .is_some()
        );
        drop(lock);
        assert_eq!(snapshot(doc.id, &backup, true, before).error_message, None);
        assert_eq!(rev(), before);
        assert_eq!(fs::read(root.join(&backup))?, old);
        assert!(
            snapshot(doc.id, &backup, false, before)
                .error_message
                .is_some()
        );
        #[cfg(unix)]
        assert!(
            snapshot(doc.id, &name.replace('/', "\\"), false, before)
                .error_message
                .is_some()
        );
        assert_eq!(snapshot(doc.id, &name, false, before).error_message, None);
        assert_ne!(rev(), before);
        assert!(eda_session::lease::Lease::acquire(&root.join(&name), true).is_err());
        assert_eq!(fs::read(root.join(&name))?, old);
        assert_eq!(fs::read(root.join(&doc.path))?, old);
        assert_eq!(
            snapshot(doc.id, "bad", true, before).error_code.as_deref(),
            Some("StaleRevision")
        );
        assert_eq!(
            load_project(&path)?
                .manifest
                .documents
                .iter()
                .find(|v| v.id == doc.id)
                .unwrap()
                .path,
            name
        );
    }
    let bom = s.active_bom.unwrap();
    let mut settings = bom.settings;
    settings.quantity = 99;
    let r = c.execute(
        rev(),
        Command::SetActiveBom {
            settings: Box::new(settings),
        },
    )?;
    assert_eq!(r.error_message, None);
    let transaction_id = host.engine.lock().unwrap().undo_tip().unwrap();
    let before = rev();
    assert_eq!(
        snapshot(bom.id, "parts-copy.edabom", true, before).error_message,
        None
    );
    assert_eq!(rev(), before);
    assert_eq!(
        eda_format::project_io::parse_bom(&fs::read(root.join("parts-copy.edabom"))?)?
            .settings
            .quantity,
        99
    );
    assert_eq!(
        snapshot(bom.id, "New.edabom", false, before).error_message,
        None
    );
    assert_eq!(
        c.execute(rev(), Command::Undo { transaction_id })?
            .error_message,
        None
    );
    assert_ne!(c.snapshot()?.active_bom.unwrap().settings.quantity, 99);
    assert_eq!(
        snapshot(s.pcb.id, "Later.edapcb", false, rev()).error_message,
        None
    );
    assert_eq!(
        load_project(&path)?.active_bom.unwrap().settings.quantity,
        99
    );
    assert_eq!(
        c.request(Operation::SaveDocument {
            document_id: bom.id
        })?
        .error_message,
        None
    );
    assert_ne!(
        load_project(&path)?.active_bom.unwrap().settings.quantity,
        99
    );
    assert_eq!(
        c.execute(rev(), Command::Redo { transaction_id })?
            .error_message,
        None
    );
    assert_eq!(c.snapshot()?.active_bom.unwrap().settings.quantity, 99);
    assert_eq!(
        c.execute(
            rev(),
            Command::SetProjectParameters {
                parameters: vec![eda_model::parameters::Parameter {
                    name: "Test".into(),
                    value: "1".into()
                }]
            }
        )?
        .error_message,
        None
    );
    assert!(
        snapshot(s.pcb.id, "Blocked.edapcb", false, rev())
            .error_message
            .is_some()
    );
    assert_eq!(
        snapshot(s.pcb.id, "Backup.edapcb", true, rev()).error_message,
        None
    );
    drop(host);
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn nested_snapshot_keeps_owner_history_without_source_folder_or_neighbor_archives()
-> anyhow::Result<()> {
    use eda_format::{cfb, history, project_io};
    use eda_session::local_history::{restore, versions};
    let root = std::env::temp_dir().join(format!("history-{}", Id::new_v4()));
    let path = root.join("A.edaproj");
    let mut state = fixture::power_io();
    let pcb = state.pcb.id;
    state
        .manifest
        .documents
        .iter_mut()
        .find(|d| d.id == pcb)
        .unwrap()
        .path = "old/Board.edapcb".into();
    fs::create_dir_all(root.join("old"))?;
    let mut e = eda_engine::Engine::new(state);
    save_all(&path, e.snapshot())?;
    let source = root.join("old/Board.edapcb");
    let target = root.join("nested/Board.edapcb");
    fs::create_dir(target.parent().unwrap())?;
    let peer = target.with_file_name("Previous.edapcb");
    fs::copy(&source, &peer)?;
    let archive = |name: &std::path::Path, revision| -> anyhow::Result<()> {
        let current = fs::read(name)?;
        let mut previous = cfb::read_bytes(&current)?;
        previous.revision = revision;
        cfb::write(name, &previous)?;
        history::save_document(name, pcb, revision, &current, |_| Ok(()))?;
        Ok(())
    };
    archive(&source, 42)?;
    archive(&peer, 314)?;
    let prior = versions(&path, &e.snapshot().manifest, pcb)?;
    assert_eq!(prior[0].revision, 42);
    let foreign = history::retained_versions(&peer, pcb)?[0]
        .file_name()
        .unwrap()
        .to_owned();
    e.publish_snapshot(&path, pcb, &target, false, |_, _| Ok(()), || Ok(()))?;
    archive(&source, 77)?;
    fs::remove_dir_all(root.join("old"))?;
    let mut reopened = load_project(&path)?;
    let retained = versions(&path, &reopened.manifest, pcb)?;
    assert_eq!(retained.len(), 1);
    assert_eq!(retained[0].key, prior[0].key);
    restore(&path, &reopened, pcb, &prior[0].key)?;
    assert!(restore(&path, &reopened, pcb, foreign.to_str().unwrap()).is_err());
    reopened.pcb.revision += 1;
    project_io::save_one(&path, &reopened, pcb)?;
    assert_eq!(versions(&path, &reopened.manifest, pcb)?.len(), 2);
    assert_eq!(history::retained_versions(&peer, pcb)?.len(), 1);
    fs::remove_dir_all(root.join(".eda/history"))?;
    assert!(versions(&path, &load_project(&path)?.manifest, pcb)?.is_empty());
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn numbering_read_only_and_interrupted_save_retry() {
    let root = std::env::temp_dir().join(format!("numbering-{}", Id::new_v4()));
    let path = root.join("numbering.cfproj");
    let s = load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_hierarchical/power_io.edaproj"),
    )
    .unwrap();
    save_all(&path, &s).unwrap();
    let s = load_project(&path).unwrap();
    let mut settings = eda_engine::numbering::load(&s.manifest, &s.schematic).unwrap();
    settings.automatic = true;
    settings.refresh();
    let documents = settings
        .order
        .iter()
        .enumerate()
        .map(|(i, &id)| (id, format!("Document {i}")))
        .collect();
    let command = Command::NumberSheets {
        edit: Box::new(eda_engine::numbering::Edit {
            settings,
            documents,
        }),
    };
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let c = Client::attach_as(&path, Origin::Desktop).unwrap();
    let rev = c.request(Operation::ProjectGet).unwrap().project_revision;
    let sheets: Vec<_> = s
        .manifest
        .documents
        .iter()
        .filter(|d| d.kind == Schematic)
        .collect();
    let locked = root.join(&sheets[1].path);
    let prior = fs::metadata(&locked).unwrap().permissions();
    let mut locked_mode = prior.clone();
    locked_mode.set_readonly(true);
    fs::set_permissions(&locked, locked_mode).unwrap();
    assert_eq!(
        c.execute(rev, command.clone())
            .unwrap()
            .error_code
            .as_deref(),
        Some("ReadOnly")
    );
    fs::set_permissions(&locked, prior).unwrap();
    assert_eq!(c.execute(rev, command).unwrap().error_message, None);
    let blocked = eda_format::history::member_dir(&root, &s.manifest, sheets[1].id).unwrap();
    fs::create_dir_all(blocked.parent().unwrap()).unwrap();
    fs::write(&blocked, b"history failure").unwrap();
    let failed = c.request(Operation::SaveAll).unwrap();
    assert!(failed.error_message.is_some());
    let intent = eda_format::project_io::inspect_save_intent(&path)
        .unwrap()
        .unwrap();
    assert_eq!(
        intent.iter().map(|i| i.state).collect::<Vec<_>>(),
        ["target", "prior", "prior"]
    );
    fs::remove_file(blocked).unwrap();
    assert_eq!(c.request(Operation::SaveAll).unwrap().error_message, None);
    assert_eq!(
        c.request(Operation::DocumentStatus).unwrap().result,
        Some(serde_json::json!([]))
    );
    drop(host);
    let reopened = load_project(&path).unwrap();
    assert!(eda_engine::numbering::automatic(&reopened.manifest));
    assert!(
        reopened
            .schematic
            .sheets
            .iter()
            .all(|s| s.page.document_number.starts_with("Document "))
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn output_job_repair_checks_identity_and_preserves_independent_generation() {
    use eda_session::host::missing::Choice;
    let dir = std::env::temp_dir().join(format!("repair-{}", Id::new_v4()));
    let path = dir.join("Demo.cfproj");
    let s = fixture::power_io();
    save_all(&path, &s).unwrap();
    let mut e = eda_engine::Engine::new(s);
    let id = e
        .add_document(&path, OutputJob, Some("Assembly"), None)
        .unwrap()
        .id;
    let stale = dir.join("Stale.cfoutjob");
    fs::write(
        &stale,
        eda_format::manifest::write_output_job(e.snapshot().job(id).unwrap()).unwrap(),
    )
    .unwrap();
    e.execute(
        e.revision(),
        Command::ForOutputJob {
            job_id: id,
            operation: Box::new(Command::EditOutputs {
                edit: eda_engine::outputs::Edit::RenameJob {
                    name: "Newer".into(),
                },
            }),
        },
    )
    .unwrap();
    e.resolve_pending(&path, &[id], &[], &Default::default())
        .unwrap();
    let job = dir.join("Assembly.cfoutjob");
    let backup = dir.join("Replacement.cfoutjob");
    {
        let h = Host::start(&path, SessionMode::Visible).unwrap();
        let c = Client::attach_as(&path, Origin::Mcp).unwrap();
        let rev = c.request(Operation::Snapshot).unwrap().project_revision;
        fs::rename(&job, &backup).unwrap();
        assert!(h.missing_files().contains("Assembly.cfoutjob"));
        for (job_id, ok) in [(Some(id), false), (None, true)] {
            let response = c
                .request(Operation::OutputsGenerate {
                    job_id,
                    destination: dir.join("live"),
                    checked_revision: rev,
                })
                .unwrap();
            assert_eq!(
                response.error_message.is_none(),
                ok,
                "{:?}",
                response.error_message
            );
        }
        let mut wrong = e.snapshot().job(id).unwrap().clone();
        wrong.variant_id = Some(Id::new_v4());
        let incompatible = dir.join("Wrong.cfoutjob");
        fs::write(
            &incompatible,
            eda_format::manifest::write_output_job(&wrong).unwrap(),
        )
        .unwrap();
        assert!(
            h.review_missing(
                rev,
                vec![Choice::update(&path, "Assembly.cfoutjob", &incompatible).unwrap()]
            )
            .is_err()
        );
    }
    fs::copy(&stale, &job).unwrap();
    assert!(load_project(&path).unwrap().unavailable_jobs[&id].contains("Stale"));
    fs::remove_file(&job).unwrap();
    for incompatible in [false, true] {
        if incompatible {
            fs::copy(dir.join("fabrication.cfoutjob"), &job).unwrap();
        }
        let h = Host::start(&path, SessionMode::Visible).unwrap();
        let c = Client::attach_as(&path, Origin::Mcp).unwrap();
        let revision = c.request(Operation::Snapshot).unwrap().project_revision;
        assert!(c.snapshot().unwrap().unavailable_jobs.contains_key(&id));
        let generate = |job_id| {
            c.request(Operation::OutputsGenerate {
                job_id,
                destination: dir.join(format!("out-{incompatible}")),
                checked_revision: revision,
            })
            .unwrap()
        };
        assert!(generate(Some(id)).error_message.is_some());
        assert!(generate(Some(Id::new_v4())).error_message.is_some());
        assert_eq!(generate(None).error_message, None);
        assert_eq!(c.request(Operation::SaveAll).unwrap().error_message, None);
        assert_eq!(job.exists(), incompatible);
        assert!(
            h.review_missing(
                revision,
                vec![Choice::update(&path, "Assembly.cfoutjob", &stale).unwrap()]
            )
            .is_err()
        );
        let review = || {
            h.review_missing(
                revision,
                vec![Choice::update(&path, "Assembly.cfoutjob", &backup).unwrap()],
            )
            .unwrap()
        };
        let plan = review();
        assert!(
            plan.notes
                .iter()
                .any(|n| n.contains("revision") && n.contains("Replacement"))
        );
        if incompatible {
            h.apply_missing(&plan).unwrap();
            assert!(h.missing_files().is_empty());
            assert_eq!(load_project(&path).unwrap().job(id).unwrap().id, id);
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn restore_one_job_to_editor_without_overwriting_sibling_edits() {
    let dir = std::env::temp_dir().join(format!("history-{}", Id::new_v4()));
    let path = dir.join("demo.cfproj");
    let s = fixture::power_io();
    save_all(&path, &s).unwrap();
    let primary = s.output_job.id;
    let mut engine = eda_engine::Engine::new(s);
    let id = engine
        .add_document(&path, OutputJob, Some("Assembly"), None)
        .unwrap()
        .id;
    let name = engine.snapshot().job(id).unwrap().name.clone();
    engine
        .resolve_pending(&path, &[id], &[], &Default::default())
        .unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let c = Client::attach_as(&path, Origin::Desktop).unwrap();
    let get = |op| c.request(op).unwrap();
    let revision = || get(Operation::Snapshot).project_revision;
    let change = |job_id, name: &str| {
        let operation = Box::new(Command::EditOutputs {
            edit: eda_engine::outputs::Edit::RenameJob { name: name.into() },
        });
        assert_eq!(
            c.execute(revision(), Command::ForOutputJob { job_id, operation })
                .unwrap()
                .error_message,
            None
        );
    };
    change(id, "Newer");
    assert_eq!(
        get(Operation::SaveDocument { document_id: id }).error_message,
        None
    );
    let versions = get(Operation::LocalVersions { document_id: id })
        .result
        .unwrap();
    let key = versions[0]["key"].as_str().unwrap().to_string();
    let restore = |expected_revision| {
        get(Operation::RestoreLocalVersion {
            document_id: id,
            key: key.clone(),
            expected_revision,
        })
    };
    let prior = revision();
    change(primary, "Dirty");
    assert_eq!(restore(prior).error_code.as_deref(), Some("StaleRevision"));
    assert_eq!(restore(revision()).error_message, None);
    let state = c.snapshot().unwrap();
    assert_eq!(state.job(id).unwrap().name, name);
    assert_eq!(state.output_job.name, "Dirty");
    let saved = load_project(&path).unwrap();
    assert_eq!(saved.job(id).unwrap().name, "Newer");
    assert!(state.job(id).unwrap().revision > saved.job(id).unwrap().revision);
    let transaction_id = host.engine.lock().unwrap().undo_tip().unwrap();
    assert_eq!(
        c.execute(revision(), Command::Undo { transaction_id })
            .unwrap()
            .error_message,
        None
    );
    assert_eq!(c.snapshot().unwrap().job(id).unwrap().name, "Newer");
    drop(host);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conflicting_explicit_profiles_quarantine_both_owners_until_repaired() {
    use eda_engine::outputs::Edit;
    use eda_model::outputs::Generator::Bom;
    use eda_session::host::missing::Choice;
    for bad_primary in [true, false] {
        let dir = std::env::temp_dir().join(format!("conflict-{}", Id::new_v4()));
        let path = dir.join("demo.cfproj");
        let mut s = fixture::power_io();
        s.output_job = eda_engine::outputs::initial(&s, s.output_job.clone());
        save_all(&path, &s).unwrap();
        let a = s.output_job.id;
        let mut e = eda_engine::Engine::new(s);
        let mut names = vec![];
        for name in ["Assembly", "Independent"] {
            let id = e
                .add_document(&path, OutputJob, Some(name), None)
                .unwrap()
                .id;
            for edit in [
                Edit::Add { generator: Bom },
                Edit::SetLinks { links: vec![Bom] },
            ] {
                e.execute(
                    e.revision(),
                    Command::ForOutputJob {
                        job_id: id,
                        operation: Box::new(Command::EditOutputs { edit }),
                    },
                )
                .unwrap();
            }
            e.resolve_pending(&path, &[id], &[], &Default::default())
                .unwrap();
            names.push(id);
        }
        let b = names[0];
        let state = e.snapshot();
        let (damaged, source) = if bad_primary { (a, b) } else { (b, a) };
        let name = &state
            .manifest
            .documents
            .iter()
            .find(|d| d.id == damaged)
            .unwrap()
            .path;
        let original = dir.join("Original.cfoutjob");
        fs::copy(dir.join(name), &original).unwrap();
        let mut substitute = state.job(source).unwrap().clone();
        substitute.id = damaged;
        substitute.revision = state.job(damaged).unwrap().revision;
        fs::write(
            dir.join(name),
            eda_format::manifest::write_output_job(&substitute).unwrap(),
        )
        .unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let c = Client::attach_as(&path, Origin::Mcp).unwrap();
        let revision = c.request(Operation::Snapshot).unwrap().project_revision;
        let snapshot = c.snapshot().unwrap();
        assert!(snapshot.output_job.id.is_nil());
        assert!(
            snapshot.unavailable_jobs.contains_key(&a)
                && snapshot.unavailable_jobs.contains_key(&b)
        );
        for job_id in [None, Some(a), Some(b), Some(names[1])] {
            let response = c
                .request(Operation::OutputsGenerate {
                    job_id,
                    destination: dir.join("proof"),
                    checked_revision: revision,
                })
                .unwrap();
            assert_eq!(
                response.error_message.is_none(),
                job_id == Some(names[1]),
                "{:?}",
                response.error_message
            );
        }
        let plan = host
            .review_missing(
                revision,
                vec![Choice::update(&path, name, &original).unwrap()],
            )
            .unwrap();
        assert_eq!(
            plan.notes
                .iter()
                .filter(|n| n.contains("Confirm Output Job"))
                .count(),
            2
        );
        host.apply_missing(&plan).unwrap();
        let restored = load_project(&path).unwrap();
        assert!(restored.unavailable_jobs.is_empty());
        for id in [a, b, names[1]] {
            assert_eq!(restored.job(id), state.job(id));
        }
        drop(host);
        fs::remove_dir_all(dir).unwrap();
    }
}
