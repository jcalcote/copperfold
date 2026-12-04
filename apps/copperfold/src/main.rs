mod cli;
mod desktop;
mod mcp;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.as_slice() {
        [recover, action, project, folder] if recover == "recover" && action == "prior-copy" => {
            let source = std::path::Path::new(project).canonicalize()?;
            let _lock = eda_session::owner::lock_project(&source)?;
            eda_format::project_io::recover_prior_copy(&source, std::path::Path::new(folder))?;
            println!("Recovered project in {folder}");
        }
        [recover, inspect, project] if recover == "recover" && inspect == "inspect" => {
            let report =
                eda_format::project_io::inspect_save_intent(std::path::Path::new(project))?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        [project, create, folder, name] if project == "project" && create == "create" => {
            let folder = std::path::Path::new(folder);
            let path = folder.join("design.edaproj");
            if path.exists() {
                anyhow::bail!("project already exists: {}", path.display());
            }
            let state = eda_engine::fixture::empty_project(name);
            eda_format::project_io::save_all(&path, &state)?;
            println!("{}", path.display());
        }
        [fixture, create, folder] if fixture == "fixture" && create == "create" => {
            let folder = std::path::Path::new(folder);
            let state = eda_engine::fixture::power_io();
            let path = folder.join("power_io.edaproj");
            eda_format::project_io::save_all(&path, &state)?;
            println!("{}", path.display());
        }
        [mode] if mode == "desktop" => {
            if let Some(path) = desktop::pick_project(None) {
                desktop::run(&path)?;
            }
        }
        [mode, project] if mode == "desktop" => desktop::run(std::path::Path::new(project))?,
        [mode, project] if mode == "background" => {
            let _host = eda_session::host::Host::start(
                std::path::Path::new(project),
                eda_session::owner::SessionMode::Background,
            )?;
            eprintln!("background project session running; press Ctrl+C to close");
            tokio::signal::ctrl_c().await?;
        }
        [mode, project, visibility] if mode == "mcp" => {
            mcp::run(std::path::Path::new(project), visibility).await?
        }
        [mode, project] if mode == "mcp" => {
            mcp::run(std::path::Path::new(project), "background").await?
        }
        [mode, rest @ ..] if mode == "cli" => cli::run(rest)?,
        _ => {
            eprintln!(
                "Usage: copperfold project create <directory> <name> | fixture create <directory> | recover inspect <project.edaproj> | recover prior-copy <project.edaproj> <new-directory> | desktop [project.edaproj] | background <project.edaproj> | mcp <project.edaproj> [attach|background|visible] | cli <project.edaproj> <project|filter|testpoints|erc|drc|eco|apply-eco|save|export|library-search|library-preview|library-import> [arguments]"
            );
            std::process::exit(2);
        }
    }
    Ok(())
}
