#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod cli;
mod desktop;
mod mcp;
mod update;

const USAGE: &str = "\
Usage: copperfold [project.cfproj|group.cfgroup]
       copperfold --background <project.cfproj>
       copperfold cam <folder>
       copperfold cam check <folder>
       copperfold desktop [project.cfproj|group.cfgroup]
       copperfold background <project.cfproj>
       copperfold mcp <project.cfproj> [attach|background|visible]
       copperfold migrate JOB.json analyze | publish FINGERPRINT [INDEX ...] | mcp
       copperfold cli <project.cfproj> operation-status
       copperfold cli <project.cfproj> add-document <schematic|pcb|output_job|active_bom> <relative-name>
       copperfold cli <project.cfproj> outputs
       copperfold cli <project.cfproj> edit-outputs <job-uuid> <expected-revision-json> <edit-json>
       copperfold cli <project.cfproj> export <directory> [job-uuid]
       copperfold cli <project.cfproj> constraints
       copperfold cli <project.cfproj> set-constraints <expected-revision-json> <rows-json>
       copperfold cli <project.cfproj> active-bom
       copperfold cli <project.cfproj> set-active-bom <expected-revision-json> <settings-json>
       copperfold cli <project.cfproj> ipc2581 <new.cvg> [mm|inch PRECISION [REVISION_JSON]]
       copperfold cli <project.cfproj> pdf <schematics|pcb|drawings> <new.pdf> [profile-json]
       copperfold cli <project.cfproj> <project|part-options|mechanical|step-attach|step-export|git-status|git-compare|filter|testpoints|sim-parts|sim-verify|simulate|erc|drc|eco|apply-eco|save|export|local-release|library-refresh|library-search|library-preview|library-import> [arguments]
       copperfold project create <directory> <name> [managed|rules]
       copperfold project import-kicad <project.kicad_pro|project.pro|root.kicad_sch|root.sch|board.kicad_pcb> <new-directory> [--prior-project NAME]
       copperfold project import-kicad-schematic <project.kicad_pro|project.pro|root.kicad_sch|root.sch> <new-directory> [--prior-project NAME]
       copperfold project import-kicad-masks <project.cfproj> <project.kicad_pro> <new-directory>
       copperfold project import-kicad-pours <project.cfproj> <project.kicad_pro> <new-directory>
       copperfold project inspect-kicad <project.kicad_pro|project.pro|root.kicad_sch|root.sch|board.kicad_pcb> [--prior-project NAME]
       copperfold fixture create <directory>
       copperfold recover inspect <project.cfproj>
       copperfold recover candidates <project.cfproj>
       copperfold recover extract <project.cfproj> <token> <new-directory>
       copperfold recover prior-copy <project.cfproj> <new-directory>";

fn validate_project_name(name: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        !name.is_empty() && !matches!(name, "." | "..") && !name.contains(['/', '\\', ':']),
        "Enter a project name without path separators"
    );
    Ok(())
}

// A KiCad source stem is data, never an explicit native file extension.
fn imported_manifest_filename(stem: &str) -> anyhow::Result<String> {
    validate_project_name(stem)?;
    Ok(format!("{stem}.cfproj"))
}

fn manifest_filename(name: &str) -> anyhow::Result<String> {
    let name = name.trim();
    validate_project_name(name)?;
    anyhow::ensure!(
        eda_format::native::suffix(name).is_none_or(|s| s == eda_format::native::PROJECT),
        "Expected a .cfproj project name"
    );
    Ok(eda_format::native::PROJECT.filename(name))
}

fn save_import(
    folder: &std::path::Path,
    state: &eda_model::ProjectState,
) -> anyhow::Result<std::path::PathBuf> {
    use anyhow::Context;
    let path = folder.join(imported_manifest_filename(&state.manifest.name)?);
    std::fs::create_dir(folder)
        .with_context(|| format!("Create a new folder at {}", folder.display()))?;
    eda_format::project_io::save_all(&path, state)?;
    Ok(path)
}

fn main() -> anyhow::Result<()> {
    if update::dispatch()? {
        return Ok(());
    }
    // A cancelled stdio read can remain blocked on stdin until process exit.
    let runtime = tokio::runtime::Runtime::new()?;
    let result = runtime.block_on(run());
    runtime.shutdown_background();
    result?;
    update::finish()
}

fn prior(options: &[String]) -> anyhow::Result<eda_engine::kicad_project::Prior<'_>> {
    use eda_engine::kicad_project::Prior;
    match options {
        [] => Ok(Prior::Automatic),
        [flag, name] if flag == "--prior-project" => Ok(Prior::Named(name)),
        _ => anyhow::bail!("Expected --prior-project NAME"),
    }
}

async fn run() -> anyhow::Result<()> {
    let arguments = std::env::args_os()
        .skip(1)
        .map(|arg| {
            arg.into_string()
                .map_err(|arg| anyhow::anyhow!("Unsupported non-UTF-8 argument {arg:?}"))
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    let desktop_result = match arguments.as_slice() {
        [mode, _] if mode == "--installation-start" => Some(desktop::choose_and_open()),
        [] => Some(desktop::choose_and_open()),
        [mode] if mode == "desktop" => Some(desktop::choose_and_open()),
        [mode, project] if mode == "desktop" => Some(desktop::run(std::path::Path::new(project))),
        [project]
            if std::path::Path::new(project)
                .extension()
                .is_some_and(|ext| {
                    eda_format::native::PROJECT.matches(ext)
                        || eda_format::native::GROUP.matches(ext)
                }) =>
        {
            Some(desktop::run(std::path::Path::new(project)))
        }
        _ => None,
    };
    if let Some(result) = desktop_result {
        #[cfg(windows)]
        if let Err(error) = &result {
            use std::os::windows::io::AsRawHandle;
            if std::io::stderr().as_raw_handle().is_null() {
                rfd::MessageDialog::new()
                    .set_level(rfd::MessageLevel::Error)
                    .set_title("Copperfold")
                    .set_description(format!("{error:#}"))
                    .show();
            }
        }
        return result;
    }

    // Command-line modes can use the caller's console. Explorer never takes this path.
    #[cfg(windows)]
    let _ = winsafe::AttachConsole(winsafe::PidParent::Parent);

    match arguments.as_slice() {
        [command, job, rest @ ..] if command == "migrate" => {
            return desktop::ui::import_wizard::migration::run(job.as_ref(), rest).await;
        }
        [command, action, folder] if command == "cam" && action == "check" => {
            use eda_engine::cam::*;
            let s = Snapshot::load(
                &plan(folder.as_ref())?,
                Input::Folder {
                    gerber: true,
                    drill: true,
                },
                None,
            )?;
            let a = s.assignments();
            let extraction = s.extract(&a);
            let comparison = match (&extraction, &s.ipc) {
                (Ok(e), Some(_)) => Some(s.compare(&a, e)?),
                _ => None,
            };
            println!(
                "{}",
                serde_json::json!({"units":"pm","reference":s.ipc,"issues":s.issues(&a),"extraction":extraction.as_ref().ok(),"error":extraction.as_ref().err().map(ToString::to_string),"comparison":comparison,"scope":"Copperfold IPC additional check only. Null comparison means opens and shorts unchecked. No clearance check or fabrication approval."})
            );
        }
        [command, folder] if command == "cam" => {
            use eda_engine::cam::*;
            let snapshot = Snapshot::load(
                &plan(folder.as_ref())?,
                Input::Folder {
                    gerber: true,
                    drill: true,
                },
                None,
            )?;
            let assignments = snapshot.assignments();
            let issues = snapshot.issues(&assignments);
            println!(
                "{}",
                serde_json::to_string(
                    &serde_json::json!({"units":"pm","reference":snapshot.ipc,"layers":snapshot.layers,"skipped":snapshot.skipped,"assignments":assignments,"issues":issues})
                )?
            );
        }
        [recover, action, project] if recover == "recover" && action == "candidates" => {
            let recovery = desktop::ui::salvage::Recovery::new(project.as_ref())?;
            println!("{}", serde_json::to_string_pretty(&recovery.report())?);
        }
        [recover, action, project, token, folder]
            if recover == "recover" && action == "extract" =>
        {
            let recovery = desktop::ui::salvage::Recovery::new(project.as_ref())?;
            println!(
                "Recovered project at {}",
                recovery.extract(folder.as_ref(), Some(token))?.display()
            );
        }
        [recover, action, project, folder] if recover == "recover" && action == "prior-copy" => {
            let recovery = desktop::ui::salvage::Recovery::new(project.as_ref())?;
            println!(
                "Recovered project at {}",
                recovery.extract(folder.as_ref(), None)?.display()
            );
        }
        [recover, inspect, project] if recover == "recover" && inspect == "inspect" => {
            let report =
                eda_format::project_io::inspect_save_intent(std::path::Path::new(project))?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        [command, action, native, source, folder]
            if command == "project" && action == "import-kicad-masks" =>
        {
            let mut state = eda_format::project_io::load_project(&std::path::absolute(native)?)?;
            let source = std::path::Path::new(source);
            anyhow::ensure!(
                source.extension().is_some_and(|s| s == "kicad_pro") && source.is_file(),
                "Choose an existing .kicad_pro project"
            );
            let settings: serde_json::Value = serde_json::from_slice(&std::fs::read(source)?)?;
            anyhow::ensure!(settings.is_object(), "Invalid KiCad project settings");
            eda_engine::kicad_project::import_masks(&mut state, source)?;
            let path = desktop::ui::import_wizard::publish_overlay(folder.as_ref(), &state)?;
            println!(
                "Applied source tenting to {} vias and matched {} mounting holes",
                state.pcb.vias.len(),
                state.pcb.board.mounting_holes.len()
            );
            println!("{}", path.display());
        }
        [command, action, native, source, folder]
            if command == "project" && action == "import-kicad-pours" =>
        {
            let mut state = eda_format::project_io::load_project(&std::path::absolute(native)?)?;
            for note in
                eda_engine::kicad_project::import_pours_with_notices(&mut state, source.as_ref())?
            {
                eprintln!("{note}");
            }
            let fills = eda_engine::pours::fill(&state);
            println!(
                "{} polygons, {} islands. Imported board minima, default clearance and supported internal pad rules. Review other constraints separately.",
                state.pcb.board.pours.polygons.len(),
                fills.len()
            );
            println!("{}", save_import(folder.as_ref(), &state)?.display());
        }
        [command, action, project, directory, options @ ..]
            if command == "project"
                && matches!(action.as_str(), "import-kicad-schematic" | "import-kicad") =>
        {
            use eda_engine::kicad_project as migration;
            let path = std::path::Path::new(project);
            let selection = prior(options)?;
            let result = if action == "import-kicad" {
                migration::convert_project_with_prior(path, selection)
            } else {
                migration::convert_schematic_with_prior(path, selection)
            };
            let (state, report) = result.map_err(|error| {
                let mut failure = migration::refusal(path, &error);
                if action == "import-kicad"
                    && migration::Input::detect(path).ok() == Some(migration::Input::Project)
                    && let Ok((_, partial)) =
                        migration::convert_schematic_with_prior(path, selection)
                {
                    failure["schematic_only"] = partial.evidence().unwrap_or_default();
                }
                println!("{failure}");
                anyhow::anyhow!("{} · {error:#}. {}", project, failure["recovery"])
            })?;
            desktop::ui::import_wizard::publish(directory.as_ref(), &state, &report).map_err(|e|{
                println!("{}",serde_json::json!({"publication":"failed","reason":format!("{e:#}"),"recovery":"Check sources and choose a new writable folder."}));
                e
            })?;
            let mut output = report.evidence()?;
            output["conversion"] = "published".into();
            output["manifest"] = imported_manifest_filename(&state.manifest.name)?.into();
            output["log"] = "KiCad import.txt".into();
            println!("{}", serde_json::to_string_pretty(&output)?);
        }
        [command, action, project, options @ ..]
            if command == "project" && action == "inspect-kicad" =>
        {
            use eda_engine::kicad_project as migration;
            let path = std::path::Path::new(project);
            let report =
                migration::inspect_analysis(path, prior(options)?).inspect_err(|error| {
                    println!("{}", migration::refusal(path, error));
                })?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            if report["conversion"] == "refused" && report["input"] != "Project" {
                anyhow::bail!(
                    "{} · {}. {}",
                    project,
                    report["blocker"]["reason"],
                    report["blocker"]["recovery"]
                );
            }
        }
        [project, create, folder, name, options @ ..]
            if project == "project" && create == "create" =>
        {
            let folder = std::path::Path::new(folder);
            let name = name.trim();
            let path = folder.join(manifest_filename(name)?);
            let mut state = eda_engine::fixture::empty_project(name);
            state.manifest.set_workflow(match options {
                [] => true,
                [mode] if mode == "managed" => true,
                [mode] if mode == "rules" => false,
                _ => anyhow::bail!("Choose managed or rules"),
            });
            for target in std::iter::once(path.clone()).chain(
                state
                    .manifest
                    .documents
                    .iter()
                    .map(|doc| folder.join(&doc.path)),
            ) {
                anyhow::ensure!(
                    !target.try_exists()?,
                    "Project file already exists: {}",
                    target.display()
                );
            }
            eda_format::project_io::save_all(&path, &state)?;
            println!("{}", path.display());
            eprintln!("Workflow: {}", state.manifest.workflow());
        }
        [fixture, create, folder] if fixture == "fixture" && create == "create" => {
            let folder = std::path::Path::new(folder);
            let state = eda_engine::fixture::power_io();
            let path = folder.join("power_io.cfproj");
            eda_format::project_io::save_all(&path, &state)?;
            println!("{}", path.display());
        }
        [mode, project] if matches!(mode.as_str(), "--background" | "background") => {
            let path = std::path::Path::new(project);
            match eda_session::host::Host::start(path, eda_session::owner::SessionMode::Background)
            {
                Ok(host) => {
                    use std::io::Write;
                    let _ = writeln!(
                        std::io::stderr(),
                        "background project session running; press Ctrl+C to close"
                    );
                    tokio::signal::ctrl_c().await?;
                    mcp::close_background(&host).await;
                }
                Err(eda_session::host::HostError::Owner(
                    eda_session::owner::OwnerError::AlreadyOwned,
                )) => {
                    let client = eda_session::ipc::Client::wait_for_owner(
                        path,
                        eda_engine::undo::Origin::Cli,
                    )?;
                    eprintln!(
                        "Already open in {:?} session {}",
                        client.record.mode, client.record.session_id
                    );
                }
                Err(e) => return Err(e.into()),
            }
        }
        [mode, project, visibility] if mode == "mcp" => {
            mcp::run(std::path::Path::new(project), visibility).await?
        }
        [mode, project] if mode == "mcp" => {
            mcp::run(std::path::Path::new(project), "background").await?
        }
        [mode, rest @ ..] if mode == "cli" => cli::run(rest)?,
        [mode] if matches!(mode.as_str(), "--help" | "-h") => println!("{USAGE}"),
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
    Ok(())
}
