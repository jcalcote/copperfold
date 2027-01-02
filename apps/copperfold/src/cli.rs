use anyhow::{Context, Result, bail};
use eda_engine::Command;
use eda_session::host::Host;
use eda_session::ipc::{Client, Operation};
use eda_session::owner::OwnerError;
use std::path::Path;

pub fn run(arguments: &[String]) -> Result<()> {
    let [path, action, rest @ ..] = arguments else {
        bail!("expected project path and action");
    };
    if action == "library-refresh" && rest.is_empty() {
        println!(
            "{} official libraries available",
            eda_engine::library::refresh_official_catalog()?
        );
        return Ok(());
    }
    if matches!(action.as_str(), "library-search" | "library-preview") {
        let (args, offset) = if action == "library-search" && rest.len() == 4 {
            (
                &rest[..3],
                rest[3]
                    .parse::<usize>()
                    .context("expected nonnegative search offset")?,
            )
        } else {
            (rest, 0)
        };
        let [provider, locator, key] = args else {
            bail!("expected provider, source and search text or device key")
        };
        let source = eda_engine::library::open_source(provider, locator)?;
        if action == "library-search" {
            println!(
                "{}",
                serde_json::to_string_pretty(&source.search_page(key, offset)?)?
            );
        } else {
            println!("{}", serde_json::to_string_pretty(&source.resolve(key)?)?);
        }
        return Ok(());
    }
    let path = Path::new(path);
    if matches!(
        action.as_str(),
        "project" | "erc" | "drc" | "eco" | "apply-eco" | "save"
    ) && !rest.is_empty()
    {
        bail!("{action} takes no arguments")
    }
    let start = if matches!(action.as_str(), "drc" | "export" | "ipc2581") {
        Host::production_cli
    } else {
        Host::standalone_cli
    };
    let (host, client) = if action == "operation-status" {
        (
            None,
            Client::wait_for_owner(path, eda_engine::undo::Origin::Cli)
                .context("No live owner status. Inspect output before retrying.")?,
        )
    } else {
        match start(path) {
            Ok((host, client)) => (Some(host), client),
            Err(eda_session::host::HostError::Owner(OwnerError::AlreadyOwned)) => (
                None,
                Client::wait_for_owner(path, eda_engine::undo::Origin::Cli)
                    .context("attach to project owner")?,
            ),
            Err(error) => return Err(error.into()),
        }
    };
    if matches!(action.as_str(), "sim-parts" | "simulate" | "sim-verify") {
        use eda_engine::simulation;
        let state = client.snapshot()?;
        state
            .manifest
            .require(&[eda_model::DocumentKind::Schematic])
            .map_err(anyhow::Error::msg)?;

        if action == "sim-parts" {
            let (parts, _) = simulation::schematic_targets(&state);
            println!("{}", serde_json::to_string_pretty(&parts)?);
        } else {
            let setup = match rest {
                [] => eda_format::native::default_setup(path)?,
                [file] => file.into(),
                _ => bail!("Expected one .cfsim setup"),
            };
            let setup = simulation::load(&setup)?;
            let (parts, targets) = simulation::scoped_targets(&state, &setup.scope);
            for line in targets.summary(&parts, &setup) {
                eprintln!("{line}");
            }
            if action == "simulate" {
                println!("{}", targets.simulate(&parts, &setup)?);
            } else if setup.enabled.is_some() {
                let selected = setup.analyses();
                anyhow::ensure!(!selected.is_empty(), "Enable at least one analysis");
                for a in selected {
                    println!(
                        "* {}\n{}",
                        a.title(),
                        targets.study(&parts, &setup, a)?.text
                    );
                }
            } else if let Some(deck) = targets.verify(&parts, &setup)? {
                println!("{}", deck.text);
            }
        }
        return Ok(());
    }
    if action == "pdf" {
        let [source, file, options @ ..] = rest else {
            bail!(
                "pdf requires schematics, pcb or drawings, output path and optional JSON print profile"
            )
        };
        let snapshot = client.request(Operation::Snapshot)?;
        let revision = snapshot.project_revision;
        let s = serde_json::from_value(snapshot.result.context("Missing project")?)?;
        let book = eda_engine::publishing::Book::read(&s)?;
        let print = match options {
            [] if source == "pcb" => book.effective_board_print(&s),
            [] => book.schematic,
            [json] => serde_json::from_str(json)?,
            _ => bail!("Expected one print profile"),
        };
        let pages = eda_engine::publishing::pages(&s, source, &print)?;
        eda_engine::publishing::save_pdf_checked(&pages, Path::new(file), || {
            anyhow::ensure!(
                client.request(Operation::Ready)?.project_revision == revision,
                "Project changed during publication"
            );
            Ok(())
        })?;
        println!("{}", serde_json::json!({"pages":pages.len(),"file":file}));
        return Ok(());
    }
    if matches!(action.as_str(), "mechanical" | "step-export") {
        let s = client.snapshot()?;
        let scene = eda_engine::mechanical::Scene::build(&s, s.output_job.variant_id)?;
        if action == "step-export" {
            let (file, skip_free) = match rest {
                [file] => (file, false),
                [file, flag] if flag == "--skip-free" => (file, true),
                _ => bail!("Expected output STEP path and optional --skip-free"),
            };
            let (data, approx) = scene.step_options(&s, skip_free)?;
            eda_engine::mechanical::save_new(Path::new(file), &data)?;
            eprintln!("{}", eda_engine::mechanical::STEP_LIMITS);
            eprintln!("{}", scene.export_details(approx.len(), skip_free));
        }
        println!("{}", serde_json::to_string_pretty(&scene.report())?);
        return Ok(());
    }
    let response = match action.as_str() {
        "pcb-placements" | "pcb-move-component" => {
            let snapshot = client.request(Operation::Snapshot)?;
            let revision = if host.is_some() {
                saved_revision(&snapshot)?
            } else {
                serde_json::to_value(snapshot.project_revision)?
            };
            if action == "pcb-placements" {
                anyhow::ensure!(rest.is_empty(), "pcb-placements takes no arguments");
                let state = snapshot.result.context("Missing board")?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"expected_revision":revision,"components":state["pcb"]["components"]})
                    )?
                );
                return Ok(());
            }
            let [expected, args] = rest else {
                bail!("Expected pcb-move-component EXPECTED_REVISION_JSON MOVE_JSON")
            };
            anyhow::ensure!(
                serde_json::from_str::<serde_json::Value>(expected)? == revision,
                "StaleRevision: review pcb-placements again"
            );
            client.execute(snapshot.project_revision, placement_command(args)?)?
        }
        "part-options" => {
            let revision = client.request(Operation::ProjectGet)?.project_revision;
            let state = client.snapshot()?;
            let [id, changes @ ..] = rest else {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&state.schematic.components)?
                );
                return Ok(());
            };
            let component_id = id.parse()?;
            let mut options = state
                .schematic
                .components
                .iter()
                .find(|c| c.id == component_id)
                .context("Unknown component ID")?
                .part_options
                .clone();
            if changes.is_empty() {
                println!("{}", serde_json::to_string_pretty(&options)?);
                return Ok(());
            }
            for pair in changes {
                let (key, value) = pair
                    .split_once('=')
                    .context("Use name=true or name=false")?;
                let field = match key {
                    "schematic_only" => &mut options.schematic_only,
                    "exclude_from_sim" => &mut options.exclude_from_sim,
                    "exclude_from_bom" => &mut options.exclude_from_bom,
                    "exclude_from_pos_files" => &mut options.exclude_from_pos_files,
                    "reconcile_assembly" => &mut options.reconcile_assembly,
                    "dnp" => &mut options.dnp,
                    _ => {
                        bail!(
                            "Expected schematic_only, exclude_from_sim, exclude_from_bom, exclude_from_pos_files, reconcile_assembly or dnp"
                        )
                    }
                };
                *field = value.parse()?;
            }
            client.execute(
                revision,
                Command::SetPartOptions {
                    component_id,
                    options,
                },
            )?
        }
        "step-attach" => {
            let [reference, file] = rest else {
                bail!("Expected designator and STEP path")
            };
            let rev = client.request(Operation::ProjectGet)?.project_revision;
            let state = client.snapshot()?;
            let mut matches = state
                .pcb
                .components
                .iter()
                .filter(|c| c.designator == *reference);
            let footprint = matches.next().context("Unknown component")?.footprint_id;
            if matches.next().is_some() {
                bail!("Ambiguous designator. Select the board instance in PCB 3D.")
            }
            if let Some(previous) = eda_engine::mechanical::linked(&state, footprint)
                && (previous.count() > 1 || !previous.bindings.is_empty() || previous.missing)
            {
                bail!("Use 3D Body → Load STEP to preserve individual placements and visibility.")
            }
            let model = eda_engine::mechanical::read(Path::new(file))?;
            client.execute(
                rev,
                Command::SetStepModel {
                    footprint,
                    model: Some(model),
                },
            )?
        }
        "git-status" | "git-compare" => {
            let action = match (action.as_str(), rest) {
                ("git-status", []) => eda_engine::vcs::Action::Status,
                ("git-compare", [id]) => eda_engine::vcs::Action::Compare(id.clone()),
                _ => bail!("Expected git-status or git-compare <full commit ID>"),
            };
            client.request(Operation::VersionControl {
                action,
                stamp: String::new(),
                expected_revision: client.request(Operation::DocumentStatus)?.project_revision,
            })?
        }
        "constraints" | "active-bom" => {
            let response = client.request(if action == "constraints" {
                Operation::Requirements
            } else {
                Operation::BomSnapshot
            })?;
            if response.result.is_some() {
                let mut json = serde_json::to_value(&response)?;
                json["expected_revision"] = if host.is_some() {
                    saved_revision(&response)?
                } else {
                    json["project_revision"].clone()
                };
                println!("{}", serde_json::to_string_pretty(&json)?);
                return Ok(());
            }
            response
        }
        "set-constraints" | "set-active-bom" => {
            let [expected, settings] = rest else {
                bail!(
                    "Supply expected_revision JSON from the corresponding query and the new JSON value"
                )
            };
            let revision = if host.is_some() {
                let snapshot = client.request(if action == "set-constraints" {
                    Operation::Requirements
                } else {
                    Operation::BomSnapshot
                })?;
                if saved_revision(&snapshot)?
                    != serde_json::from_str::<serde_json::Value>(expected)?
                {
                    bail!("StaleRevision: review the current snapshot again")
                }
                snapshot.project_revision
            } else {
                serde_json::from_str(expected)?
            };
            client.execute(
                revision,
                if action == "set-constraints" {
                    Command::ReplaceRequirements {
                        rows: serde_json::from_str(settings)?,
                    }
                } else {
                    Command::SetActiveBom {
                        settings: serde_json::from_str(settings)?,
                    }
                },
            )?
        }
        "add-document" => {
            let [kind, name] = rest else {
                bail!(
                    "Expected schematic, pcb, active_bom or output_job and a project-relative name"
                )
            };
            client.request(Operation::AddDocument {
                expected_revision: client.request(Operation::ProjectGet)?.project_revision,
                kind: serde_json::from_value(serde_json::json!(kind))?,
                name: Some(name.clone()),
                page: None,
            })?
        }
        "project" => client.request(Operation::ProjectGet)?,
        "testpoints" => {
            let [stage] = rest else {
                bail!("testpoints requires fabrication or assembly");
            };
            client.request(Operation::ProbeReport {
                stage: serde_json::from_value(serde_json::Value::String(stage.clone()))?,
            })?
        }
        "filter" => {
            let [document, expression] = rest else {
                bail!("filter requires pcb or schematic and a query expression");
            };
            let project = client
                .request(Operation::ProjectGet)?
                .result
                .context("project metadata")?;
            let docs = project
                .get("documents")
                .and_then(|v| v.as_array())
                .context("project documents")?;
            let id = docs
                .iter()
                .find(|d| d["kind"].as_str() == Some(document))
                .and_then(|d| d["id"].as_str())
                .context("document not found")?
                .parse()?;
            client.request(Operation::FilterObjects {
                document_id: id,
                expression: expression.clone(),
            })?
        }
        "erc" => client.request(Operation::ErcRun)?,
        "operation-status" if rest.is_empty() => client.request(Operation::OperationStatus)?,
        "drc" => client.request(Operation::DrcRun)?,
        "eco" => client.request(Operation::EcoPropose)?,
        "library-import" => {
            let [provider, locator, key] = rest else {
                bail!("expected provider, source and device key")
            };
            let revision = client.request(Operation::ProjectGet)?.project_revision;
            let part = eda_engine::library::open_source(provider, locator)?.resolve(key)?;
            client.execute(
                revision,
                Command::ImportLibraryPart {
                    part: Box::new(part),
                },
            )?
        }
        "apply-eco" => {
            let proposal = client.propose_eco()?;
            if proposal.requires_matching() {
                bail!(
                    "Review unmatched components or nets in Design → Update PCB Document before applying"
                )
            }
            let enabled_row_ids = proposal.rows.iter().map(|row| row.id).collect();
            client.execute(
                proposal.project_revision,
                Command::ApplyEco {
                    proposal,
                    enabled_row_ids,
                },
            )?
        }
        "save" => client.request(Operation::SaveAll)?,
        "ipc2581" => {
            use eda_engine::exchange::Settings;
            let (destination, settings, rev) = match rest {
                [dest] => (dest, Settings::default(), None),
                [dest, units, precision, rev @ ..] if rev.len() <= 1 => (
                    dest,
                    Settings {
                        units: serde_json::from_value(serde_json::json!(units))?,
                        precision: precision.parse()?,
                    },
                    rev.first(),
                ),
                _ => bail!("Expected ipc2581 <new.cvg> [mm|inch PRECISION [REVISION_JSON]]"),
            };
            let checked_revision = match rev {
                Some(json) => serde_json::from_str(json)?,
                None => client.request(Operation::ProjectGet)?.project_revision,
            };
            anyhow::ensure!(!destination.trim().is_empty(), "Choose a new output file");
            client.request(Operation::Ipc2581 {
                destination: std::path::absolute(destination)?,
                settings,
                checked_revision,
            })?
        }
        "local-release" => {
            use eda_session::ipc::Release;
            let [config] = rest else {
                bail!("Expected local-release CONFIG_JSON")
            };
            let expected_revision = client.request(Operation::ProjectGet)?.project_revision;
            let token = eda_model::Id::new_v4();
            let run = |action| {
                client.request(Operation::Release {
                    expected_revision,
                    token,
                    action,
                })
            };
            let prepared = run(Release::Prepare {
                config: serde_json::from_str(config)?,
                bypass: true,
            })?;
            if prepared.error_code.is_some() {
                prepared
            } else {
                run(Release::Publish)?
            }
        }
        "outputs" => {
            anyhow::ensure!(rest.is_empty(), "outputs takes no arguments");
            let mut snapshot = client.request(Operation::Snapshot)?;
            let rev = if host.is_some() {
                saved_revision(&snapshot)?
            } else {
                serde_json::to_value(snapshot.project_revision)?
            };
            let state =
                serde_json::from_value(snapshot.result.take().context("Missing snapshot")?)?;
            snapshot.result = Some(
                serde_json::json!({"files":eda_engine::outputs::directory(&state),"expected_revision":rev}),
            );
            snapshot
        }
        "edit-outputs" => {
            let [id, expected, edit] = rest else {
                bail!("Expected edit-outputs JOB_UUID EXPECTED_REVISION EDIT_JSON")
            };
            let snapshot = client.request(Operation::Snapshot)?;
            let rev = if host.is_some() {
                saved_revision(&snapshot)?
            } else {
                serde_json::to_value(snapshot.project_revision)?
            };
            anyhow::ensure!(
                serde_json::from_str::<serde_json::Value>(expected)? == rev,
                "Stale output review. Run outputs again"
            );
            client.execute(
                snapshot.project_revision,
                Command::ForOutputJob {
                    job_id: id.parse()?,
                    operation: Box::new(Command::EditOutputs {
                        edit: serde_json::from_str(edit)?,
                    }),
                },
            )?
        }
        "export" => {
            let [destination, extra @ ..] = rest else {
                bail!("export requires an output directory");
            };
            let checked_revision = client.request(Operation::ProjectGet)?.project_revision;
            anyhow::ensure!(extra.len() <= 1, "Expected export DIR [JOB_UUID]");
            client.request(Operation::OutputsGenerate {
                job_id: extra.first().map(|v| v.parse()).transpose()?,
                destination: std::path::absolute(destination)?,
                checked_revision,
            })?
        }
        _ => bail!("unknown CLI action: {action}"),
    };
    if matches!(
        action.as_str(),
        "set-constraints"
            | "set-active-bom"
            | "add-document"
            | "edit-outputs"
            | "pcb-move-component"
            | "part-options"
            | "apply-eco"
            | "library-import"
            | "step-attach"
    ) && host.is_some()
        && response.error_code.is_none()
    {
        let saved = client.request(Operation::SaveAll)?;
        if let Some(error) = saved.error_message {
            bail!("edit applied but save failed: {error}");
        }
    }
    println!("{}", serde_json::to_string_pretty(&response)?);
    // Findings belong to a successfully completed check. An owner error
    // means the operation itself failed, even with a valid JSON response.
    if let Some(code) = response.error_code {
        bail!("{}", response.error_message.unwrap_or(code));
    }
    drop(host);
    Ok(())
}

// A standalone CLI invocation closes its own session. Bind a later standalone
// edit to the contents and revisions reviewed, including the design sources.
fn saved_revision(snapshot: &eda_session::ipc::Response) -> Result<serde_json::Value> {
    use sha2::{Digest, Sha256};
    let state = snapshot.result.as_ref().context("Cannot verify snapshot")?;
    let digest = Sha256::digest(serde_json::to_vec(state)?);
    Ok(serde_json::json!({"saved":format!("{digest:x}")}))
}

fn placement_command(raw: &str) -> Result<Command> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Move<'a> {
        component_id: eda_model::Id,
        position: eda_engine::Coordinate,
        #[serde(borrow)]
        rotation: &'a serde_json::value::RawValue,
        bottom: bool,
    }
    let Move {
        component_id,
        position,
        rotation,
        bottom,
    } = serde_json::from_str(raw)?;
    let rotation = eda_model::Angle::from_micro(
        eda_model::Angle::parse_micro(rotation.get()).map_err(anyhow::Error::msg)?,
    );
    Ok(Command::MovePcbComponent {
        component_id,
        position,
        rotation,
        bottom,
    })
}
#[test]
fn precise_placement_cli_rejects_ambiguous_angles() {
    let json = |a: &str| {
        format!(
            r#"{{"component_id":"00000000-0000-0000-0000-000000000123","bottom":false,"position":{{"x":"1","y":"2","unit":"native"}},"rotation":{a}}}"#
        )
    };
    let Command::MovePcbComponent { rotation, .. } =
        placement_command(&json("-22.375001")).unwrap()
    else {
        panic!()
    };
    assert_eq!(rotation.micro(), 337_624_999);
    for a in [
        "1e999",
        "360.001",
        "1e-500",
        "37.0000000000000001",
        "-360.000000000000001",
        "-360.1",
        "0.1234567",
        "NaN",
        "null",
        "12,\"rotation\":13",
        "12,\"rotation_degrees\":14",
    ] {
        assert!(placement_command(&json(a)).is_err())
    }
}
